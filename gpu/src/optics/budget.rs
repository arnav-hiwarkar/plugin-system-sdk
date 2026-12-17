//! Logical buffer admission for one optical submission under the renderer lock.
use super::*;
use crate::Gpu;

// Two inclusive 8192-step transfer curves. Check the producer before upload.
pub(super) const RESPONSE_WORDS: usize = 2 * 8193;

impl Gpu {
    /// Four maximum-size 32 MiB planes, plus 16 MiB for tables and dispatch records.
    /// Callers may tighten this per-submission ceiling.
    pub const OPTICAL_BUFFER_LIMIT: u64 = 144 << 20;

    /// Estimate optical GPU buffer bytes for already scaled passes on the live device.
    /// May open the device. Busy, unavailable and unsupported requests return None.
    /// This snapshot reserves nothing. Dispatch checks again under the same renderer lock.
    pub fn optical_working_set(passes: &[Pass], size: [usize; 2]) -> Option<u64> {
        let plan = admitted(passes, size)?;
        let mut state = RENDERER.try_lock().ok()?;
        let gpu = Renderer::acquire(&mut state)?;
        Some(Layout::live(gpu, &plan.passes, size, u64::MAX)?.total)
    }

    /// A scale-one proposal for the direct portrait route. Keep Aperture on the
    /// verified route. A declined proposal leaves the CPU source untouched.
    pub fn optics_with_budget(
        passes: &[Pass],
        luma: [f32; 3],
        width: usize,
        linear: &[[f32; 4]],
        stop: &dyn Fn() -> bool,
        ceiling: u64,
    ) -> Option<Vec<[f32; 4]>> {
        if passes.len() > 4 || passes.iter().any(|p| matches!(p, Pass::Aperture { .. })) {
            return None;
        }
        dispatch_with_budget(passes, luma, width, 1., linear, stop, ceiling)
    }

    /// As in comparison(), with a per-sample byte ceiling and CPU verification.
    pub fn comparison_with_budget<const BYTES: u64>() -> craft_field::optics::Comparison {
        craft_field::optics::Comparison::scaled(|passes, luma, width, scale, linear, stop| {
            dispatch_with_budget(passes, luma, width, scale, linear, stop, BYTES)
        })
    }
}

#[derive(Default)]
struct Cache {
    scratch: u64,
    empty: u64,
    response: u64,
}

pub(super) struct Layout {
    pub(super) size: [usize; 2],
    pub(super) bytes: usize,
    pub(super) in_place: bool,
    pub(super) direct: bool,
    pub(super) stride: usize,
    pub(super) uniform_bytes: usize,
    total: u64,
}

impl Layout {
    pub(super) fn live(gpu: &Renderer, passes: &[Pass], size: [usize; 2], ceiling: u64) -> Option<Self> {
        let cache = Cache {
            scratch: gpu.optical_scratch.as_ref().map_or(0, |(b, _)| b.size()),
            empty: gpu.empty_pattern.get().map_or(0, wgpu::Buffer::size),
            response: gpu.diffusion_response.get().map_or(0, wgpu::Buffer::size),
        };
        Self::plan(passes, size, gpu.device.features(), &gpu.device.limits(), cache, ceiling)
    }

    // Only called after admission in production. Replay the actual record schedule
    // without building any table, uploading pixels or touching a reservation.
    fn plan(passes: &[Pass], size: [usize; 2], features: wgpu::Features, limits: &wgpu::Limits, mut cache: Cache, ceiling: u64) -> Option<Self> {
        let [w, h] = size;
        let bytes = w.checked_mul(h)?.checked_mul(16)?;
        let plane = u64::try_from(bytes).ok()?;
        let storage = limits.max_storage_buffer_binding_size.min(limits.max_buffer_size);
        if plane == 0
            || plane > storage
            || CONFIG_BYTES as u64 > limits.max_uniform_buffer_binding_size
            || limits.max_compute_workgroup_size_x < 8
            || limits.max_compute_workgroup_size_y < 8
            || limits.max_compute_invocations_per_workgroup < 64
            || limits.max_storage_buffers_per_shader_stage < 3
            || limits.max_uniform_buffers_per_shader_stage == 0
            || limits.max_bindings_per_bind_group < 4
        {
            return None;
        }
        let in_place = passes.iter().all(pointwise);
        // In-place leaves any old scratch resident alongside the dummy binding.
        // A smaller old scratch is dropped before allocating its replacement.
        let scratch = if in_place { cache.scratch.checked_add(16)? } else { cache.scratch.max(plane) };
        let mut tables = [None; 4];
        let mut dispatches = 0usize;
        for (&pass, _) in groups(passes) {
            emit(pass, |op, radius, args, _, weights| {
                dispatches = dispatches.checked_add(1)?;
                let edge = match op {
                    8 => h.div_ceil(64),
                    9 => w.div_ceil(64),
                    _ => w.max(h).div_ceil(8),
                };
                if edge > limits.max_compute_workgroups_per_dimension as usize {
                    return None;
                }
                if matches!(op, 8 | 9) && radius == 1 {
                    cache.response = cache.response.max((RESPONSE_WORDS * 4) as u64);
                } else if let Some(key) = TableKey::new(pass, op, radius, args, weights, size) {
                    table_for(&mut tables, key, || {
                        let words = match key {
                            // Header plus at most one chord per row.
                            TableKey::Aperture(r, ..) => 1 + 3 * (2 * usize::from(r) + 1),
                            TableKey::Ramp(n, _) => n.checked_mul(3)?,
                            TableKey::Raster(..) => h,
                            TableKey::Crt(..) => w.checked_mul(3)?.checked_add(h)?,
                        };
                        u64::try_from(words.checked_mul(4)?).ok().filter(|&n| n <= storage)
                    })?;
                } else {
                    cache.empty = cache.empty.max(4);
                }
                Some(())
            })?;
        }
        if dispatches == 0 || cache.response > storage || cache.empty > storage {
            return None;
        }
        let stride = CONFIG_BYTES.checked_next_multiple_of((limits.min_uniform_buffer_offset_alignment as usize).max(1))?;
        let uniform_bytes = stride.checked_mul(dispatches)?;
        let uniform = u64::try_from(uniform_bytes).ok()?;
        if uniform > limits.max_buffer_size {
            return None;
        }
        let direct = direct_upload_read(features, in_place, dispatches);
        let readback = if direct { 0 } else { plane };
        let mapped =
            tables.iter().flatten().try_fold(plane.checked_add(uniform)?.checked_add(cache.response)?, |n, (_, bytes)| n.checked_add(*bytes))?;
        // On non-mappable devices reserve a second copy of every mapped upload.
        // Even a cached response may have a pending copy after cancellation.
        let copies = if features.contains(wgpu::Features::MAPPABLE_PRIMARY_BUFFERS) { 1 } else { 2 };
        let total = mapped.checked_mul(copies)?.checked_add(cache.empty)?.checked_add(scratch)?.checked_add(readback)?;
        (total <= ceiling).then_some(Self { size, bytes, in_place, direct, stride, uniform_bytes, total })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const MAP: wgpu::Features = wgpu::Features::MAPPABLE_PRIMARY_BUFFERS;
    const LENS: Pass = Pass::Lens { bend: 0.5, fringe: 0., shade: 0. };
    const GRAIN: Pass = Pass::Grain { amount: 0.125, chroma: 0., cell: 1, seed: 9 };

    #[test]
    fn exact_limit_is_inclusive_and_tracks_readback_parity() {
        let p = 1920 * 1080 * 16u64;
        let limits = wgpu::Limits { min_uniform_buffer_offset_alignment: 256, ..Default::default() };
        for (passes, features, expected) in [
            (&[GRAIN, GRAIN][..], MAP, p + 16 + 256 + 4),
            (&[LENS, GRAIN], MAP, 3 * p + 256 + 4),
            (&[LENS, LENS], MAP, 2 * p + 512 + 4),
            (&[LENS], wgpu::Features::empty(), 4 * p + 512 + 4),
        ] {
            let plan = |cap| Layout::plan(passes, [1920, 1080], features, &limits, Cache::default(), cap);
            assert_eq!(plan(expected).unwrap().total, expected);
            assert!(plan(expected - 1).is_none());
        }
    }

    #[test]
    fn warm_cache_counts_tail_and_idle_resources() {
        let plan = |pass, cap| Layout::plan(&[pass], [4, 4], MAP, &wgpu::Limits::default(), Cache { scratch: 4096, empty: 4, response: 65544 }, cap);
        for (pass, extra) in [(GRAIN, 16), (LENS, 256)] {
            let total = 4096 + 4 + 65544 + 256 + 256 + extra;
            assert_eq!(plan(pass, total).unwrap().total, total);
            assert!(plan(pass, total - 1).is_none());
        }
    }

    #[test]
    fn keyed_tables_and_shared_response_are_charged_once() {
        let crt = Pass::Crt { pitch: 3, scan: 0.2, grille: 0.3, split: 0 };
        let raster = Pass::Raster { lines: 10, depth: 0.5, phase: 0., gain: 1. };
        let diffusion = Pass::Diffusion { radius: 2, threshold: 0., knee: 0., gain: 1., tint: [1.; 3], perceptual: true };
        let total = |passes: &[Pass]| Layout::plan(passes, [10, 8], MAP, &wgpu::Limits::default(), Cache::default(), u64::MAX).unwrap().total;
        assert_eq!(total(&[crt, crt, raster, raster]), 1280 + 16 + 4 * 256 + 4 * (30 + 8 + 8));
        assert_eq!(total(&[diffusion, diffusion]), 2 * 1280 + 4 * 256 + 65544);
        let contour =
            Pass::Contour { threshold: 0., softness: 0.5, gain: 1., colors: [[1.; 3]; 3], vertical: true, alpha_edges: false, background: 0. };
        let iris = Pass::Aperture { radius: 3, threshold: 0., knee: 0., gain: 1., tint: [1.; 3], blades: 0, angle: 0., aspect: 1. };
        assert_eq!(total(&[contour, iris]), 2 * 1280 + 512 + 8 * 12 + 4 * (1 + 3 * 7));
    }

    #[test]
    fn invalid_shapes_overflow_and_device_limits_decline() {
        assert!(admitted(&[LENS], [usize::MAX, 2]).is_none());
        assert!(admitted(&[LENS], [3840, 2160]).is_none());
        assert!(admitted(&[LENS; 5], [1, 1]).is_none());
        let plan = |limits, scratch| Layout::plan(&[GRAIN], [16, 16], MAP, &limits, Cache { scratch, ..Default::default() }, u64::MAX);
        assert!(plan(wgpu::Limits::default(), u64::MAX).is_none());
        for limits in [
            wgpu::Limits { max_buffer_size: 4095, ..Default::default() },
            wgpu::Limits { max_storage_buffer_binding_size: 4095, ..Default::default() },
            wgpu::Limits { max_uniform_buffer_binding_size: 175, ..Default::default() },
            wgpu::Limits { max_compute_workgroups_per_dimension: 1, ..Default::default() },
        ] {
            assert!(plan(limits, 0).is_none());
        }
    }

    #[test]
    fn refusal_preserves_cpu_result_without_a_device() {
        use craft_field::optics::Primaries;
        let stack = Optics { version: 7, passes: vec![LENS] }.bind(None, 1., 1., 1.).unwrap();
        let read = |i: usize| [i as f32 / 16., 0.2, 0.3, 1.];
        let expected = stack.render(4, 4, 1., Primaries::Rec709, read, || false).unwrap();
        let report = Gpu::comparison_with_budget::<0>();
        let actual = stack.render_checked([4, 4], 1., Primaries::Rec709, read, || false, Some(&report)).unwrap();
        assert!(report.report().starts_with("CPU fallback on 1 frame"));
        assert!(actual.iter().zip(expected).all(|(a, b)| a.map(f32::to_bits) == b.map(f32::to_bits)));
        assert!(Gpu::optics_with_budget(&[LENS], [1., 0., 0.], 4, &[[1.; 4]; 16], &|| true, u64::MAX).is_none());
    }
}
