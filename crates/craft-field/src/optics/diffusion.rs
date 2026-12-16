//! Separable symmetric exponential diffusion. The radius controls falloff, not
//! the number of taps. Zero outside the frame lets light leave the image.
use super::{Pixel, allocate, check};

type Rgb = [f32; 3];
const BAND: usize = 48;
const ZERO: Rgb = [0.0; 3];

/// Weight of the previous sample in each directional scan. Retain about 7% at radius.
pub fn diffusion_decay(radius: u8) -> f32 {
    (-8.0 / (3.0 * f32::from(radius.max(1)))).exp()
}

// Use the sRGB transfer as a reversible artistic response on the working
// channels. No conversion of primaries. Extrapolate for positive HDR values.
fn encode_exact(x: f32) -> f32 {
    if x <= 0.0031308 { 12.92 * x } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 }
}
fn decode_exact(x: f32) -> f32 {
    if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
}

/// Host-only response shared by the CPU and shader. The first 8193 entries
/// encode linear [0,1], the next 8193 decode [0,4]. Other values use the
/// analytic extension. No frame, profile or author data enters this table.
pub fn diffusion_response() -> &'static [f32] {
    static TABLE: std::sync::OnceLock<Vec<f32>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = Vec::with_capacity(16386);
        table.extend((0..=8192).map(|i| encode_exact(i as f32 / 8192.)));
        table.extend((0..=8192).map(|i| decode_exact(i as f32 / 2048.)));
        table
    })
}
#[inline]
fn lookup(t: f32, offset: usize) -> f32 {
    let index = t as usize;
    let first = index + offset;
    let table = diffusion_response();
    let lo = table[first];
    lo + (table[first + 1] - lo) * (t - index as f32)
}
#[inline]
fn encode(x: f32) -> f32 {
    if x < 1.0 {
        lookup(x * 8192., 0)
    } else if x == 1.0 {
        1.0
    } else {
        encode_exact(x)
    }
}
#[inline]
fn decode(x: f32) -> f32 {
    if x < 4.0 { lookup(x * 2048., 8193) } else { decode_exact(x) }
}
#[derive(Clone, Copy)]
pub(super) struct Diffusion {
    pub decay: f32,
    pub k: Rgb,
    pub threshold: f32,
    pub knee: f32,
    pub tint: Rgb,
    pub perceptual: bool,
}

#[inline]
fn scan(x: Rgb, prior: Rgb, q: f32) -> Rgb {
    std::array::from_fn(|c| (1.0 - q) * x[c] + q * prior[c])
}

fn scan_row(row: &mut [Rgb], prior: &[Rgb], q: f32) {
    for (x, &v) in row.as_flattened_mut().iter_mut().zip(prior.as_flattened()) {
        *x = (1.0 - q) * *x + q * v;
    }
}

impl Diffusion {
    #[inline]
    fn extract(self, p: Pixel) -> Rgb {
        let a = p[3];
        if a == 0.0 {
            return ZERO;
        }
        let color: Rgb = std::array::from_fn(|i| {
            let x = p[i].max(0.0);
            if self.perceptual { encode((x / a).min(65504.0)) * a } else { x }
        });
        let level = color[0] * self.k[0] + color[1] * self.k[1] + color[2] * self.k[2];
        if level <= 0.0 {
            return ZERO;
        }
        let delta = level - self.threshold * a;
        let soft = self.knee * a;
        let light = if soft > 0.0 && delta.abs() < soft { (delta + soft).powi(2) / (4.0 * soft) } else { delta.max(0.0) };
        let weight = (light / level).min(1.0);
        color.map(|v| v * weight)
    }

    fn horizontal(self, src: &[Pixel], dst: &mut [Rgb]) {
        let q = self.decay;
        let mut state = ZERO;
        for (out, input) in dst.chunks_mut(16).zip(src.chunks(16)) {
            let first = input[0];
            if input[1..].iter().all(|v| v.map(f32::to_bits) == first.map(f32::to_bits)) {
                let light = self.extract(first);
                if light == ZERO && state == ZERO {
                    out.fill(ZERO);
                    continue;
                }
                for x in out {
                    state = scan(light, state, q);
                    *x = state;
                }
            } else {
                for (x, &p) in out.iter_mut().zip(input) {
                    state = scan(self.extract(p), state, q);
                    *x = state;
                }
            }
        }
        // The forward tail beyond the edge is a geometric series. Its
        // contribution fixes the reverse initial state, even for width 1.
        state = state.map(|v| v / (1.0 + q));
        let last = dst.len() - 1;
        dst[last] = state;
        for x in dst[..last].iter_mut().rev() {
            state = scan(*x, state, q);
            *x = state;
        }
    }

    #[inline]
    fn add(self, p: &mut Pixel, light: Rgb) {
        let a = p[3];
        if a == 0.0 {
            return;
        }
        for c in 0..3 {
            let t = light[c] * self.tint[c];
            // Metal may flush subnormal tails during a scan. Never send
            // negligible light through a lossy round trip on just one device.
            if t <= 1.0e-30 {
                continue;
            }
            let extra = if self.perceptual {
                let x = (p[c].max(0.0) / a).min(65504.0);
                let encoded = encode(x);
                let lit = encoded + t;
                if lit == encoded {
                    continue;
                }
                (decode(lit) - x).max(0.0)
            } else {
                t
            };
            p[c] += a * extra;
        }
    }

    pub fn apply(self, pixels: &mut [Pixel], w: usize, stop: &impl Fn() -> bool) -> Result<(), &'static str> {
        #[cfg(feature = "parallel-optics")]
        let parallel = pixels.len() >= 262_144 && w >= 256 && rayon::current_num_threads() > 1;
        #[cfg(not(feature = "parallel-optics"))]
        let parallel = false;
        self.sweep(pixels, w, stop, parallel)
    }

    // The cancellation callback can depend on the native calling thread. Never
    // hand it to a worker. Join at most 64 Ki pixels of independent rows at once.
    fn horizontal_band(self, src: &[Pixel], rows: &mut [Rgb], w: usize, stop: &impl Fn() -> bool, parallel: bool) -> Result<(), &'static str> {
        #[cfg(feature = "parallel-optics")]
        if parallel {
            use rayon::prelude::*;
            let batch = (65536 / w) * w;
            for (input, output) in src.chunks(batch).zip(rows.chunks_mut(batch)) {
                check(stop)?;
                output.par_chunks_exact_mut(w).zip(input.par_chunks_exact(w)).for_each(|(out, row)| self.horizontal(row, out));
            }
            return Ok(());
        }
        #[cfg(not(feature = "parallel-optics"))]
        let _ = parallel;
        for (input, output) in src.chunks_exact(w).zip(rows.chunks_exact_mut(w)) {
            check(stop)?;
            self.horizontal(input, output);
        }
        Ok(())
    }

    fn sweep(self, pixels: &mut [Pixel], w: usize, stop: &impl Fn() -> bool, parallel: bool) -> Result<(), &'static str> {
        if self.tint == ZERO {
            return Ok(());
        }
        let h = pixels.len() / w;
        let q = self.decay;
        // Save the causal state at each band boundary. The two vertical recurrences
        // keep their original row order. Independent horizontal filters and the final
        // transfer reuse this same allocation regardless of the worker count.
        let bands = h.div_ceil(BAND);
        let mut checkpoints = allocate((bands - 1) * w, ZERO)?;
        let mut rows = allocate(h.min(BAND) * w, ZERO)?;
        let mut state = allocate(w, ZERO)?;
        for (src, end) in pixels.chunks_exact(BAND * w).zip(checkpoints.chunks_exact_mut(w)) {
            self.horizontal_band(src, &mut rows, w, stop, parallel)?;
            for row in rows.chunks_exact(w) {
                check(stop)?;
                for (v, &x) in state.as_flattened_mut().iter_mut().zip(row.as_flattened()) {
                    *v = (1.0 - q) * x + q * *v;
                }
            }
            end.copy_from_slice(&state);
        }
        let mut back = state;
        for (b, target) in pixels.chunks_mut(BAND * w).enumerate().rev() {
            let rows = &mut rows[..target.len()];
            self.horizontal_band(target, rows, w, stop, parallel)?;
            let mut prior = if b == 0 { None } else { Some(&checkpoints[(b - 1) * w..][..w]) };
            for row in rows.chunks_exact_mut(w) {
                check(stop)?;
                if let Some(previous) = prior {
                    scan_row(row, previous, q);
                } else {
                    for x in row.as_flattened_mut() {
                        *x = (1.0 - q) * *x + q * 0.0;
                    }
                }
                prior = Some(row);
            }
            let mut below = (b + 1 < bands).then_some(back.as_slice());
            for row in rows.chunks_exact_mut(w).rev() {
                check(stop)?;
                if let Some(previous) = below {
                    scan_row(row, previous, q);
                } else {
                    for x in row.as_flattened_mut() {
                        *x /= 1.0 + q;
                    }
                }
                below = Some(row);
            }
            if b > 0 {
                back.copy_from_slice(&rows[..w]);
            }
            #[cfg(feature = "parallel-optics")]
            if parallel {
                use rayon::prelude::*;
                for (dst, lights) in target.chunks_mut(65536).zip(rows.chunks(65536)) {
                    check(stop)?;
                    dst.par_chunks_mut(1024).zip(lights.par_chunks(1024)).for_each(|(chunk, light)| {
                        for (p, &x) in chunk.iter_mut().zip(light) {
                            self.add(p, x);
                        }
                    });
                }
                continue;
            }
            for (dst, lights) in target.chunks_exact_mut(w).zip(rows.chunks_exact(w)) {
                check(stop)?;
                for (p, &x) in dst.iter_mut().zip(lights) {
                    self.add(p, x);
                }
            }
        }
        check(stop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "parallel-optics")]
    #[test]
    fn parallel_sweeps_match_ordered_scalar_bits_and_cancel_on_the_owner_thread() {
        let (w, h) = (2003, 141);
        let input: Vec<Pixel> = (0..w * h)
            .map(|i| {
                let t = (i % 991) as f32 / 990.;
                let a = if i % 13 == 0 { 0. } else { t };
                [(t - 0.2) * a, a * t * 3., a * t, a]
            })
            .collect();
        for perceptual in [false, true] {
            let filter = Diffusion { decay: diffusion_decay(42), k: [0.2, 0.7, 0.1], threshold: 0.41, knee: 0.2, tint: [0.1, 2., 0.], perceptual };
            let mut expected = input.clone();
            filter.sweep(&mut expected, w, &|| false, false).unwrap();
            let mut actual = input.clone();
            filter.sweep(&mut actual, w, &|| false, true).unwrap();
            for (a, b) in actual.iter().zip(expected) {
                assert_eq!(a.map(f32::to_bits), b.map(f32::to_bits));
            }
            let calls = std::cell::Cell::new(0);
            let owner = std::thread::current().id();
            let result = filter.sweep(
                &mut actual,
                w,
                &|| {
                    assert_eq!(std::thread::current().id(), owner);
                    calls.set(calls.get() + 1);
                    calls.get() == 2
                },
                true,
            );
            assert!(result.is_err());
        }
    }

    #[test]
    fn vanishing_light_does_not_reencode_the_background() {
        let filter = Diffusion { decay: 0.2, k: [0.3, 0.6, 0.1], threshold: 0.5, knee: 0., tint: [2.; 3], perceptual: true };
        let input = [0.1375, 0.1375, 0., 1.];
        let mut p = input;
        filter.add(&mut p, [1e-19, f32::from_bits(1), 1e-37]);
        assert_eq!(p, input);
    }

    #[test]
    fn banded_vertical_scans_match_full_frame_recurrence_bits() {
        for (w, h) in [(1, 1), (13, BAND), (17, BAND + 1), (31, BAND * 3), (29, BAND * 3 + 2)] {
            let src: Vec<Pixel> = (0..w * h)
                .map(|i| {
                    let a = (i % 9) as f32 / 8.;
                    [a * (i % 23) as f32 / 11., a * 0.37, a * -0.15, a]
                })
                .collect();
            for (radius, perceptual) in [(5, false), (28, false), (12, true)] {
                let q = diffusion_decay(radius);
                let filter = Diffusion { decay: q, k: [0.2, 0.7, 0.1], threshold: 0.15, knee: 0.1, tint: [1.6; 3], perceptual };
                let mut expected = src.clone();
                let mut light = vec![ZERO; src.len()];
                for (input, output) in src.chunks_exact(w).zip(light.chunks_exact_mut(w)) {
                    filter.horizontal(input, output);
                }
                for x in 0..w {
                    let mut state = ZERO;
                    for pixel in light[x..].iter_mut().step_by(w) {
                        state = scan(*pixel, state, q);
                        *pixel = state;
                    }
                    for y in (0..h).rev() {
                        let i = y * w + x;
                        state = if y == h - 1 { state.map(|v| v / (1. + q)) } else { scan(light[i], state, q) };
                        filter.add(&mut expected[i], state);
                    }
                }
                let mut actual = src.clone();
                filter.apply(&mut actual, w, &|| false).unwrap();
                for (a, b) in actual.iter().zip(expected) {
                    assert_eq!(a.map(f32::to_bits), b.map(f32::to_bits));
                }
            }
        }
    }

    #[test]
    fn shared_response_stays_close_to_the_analytic_transfer() {
        for i in 0..=65536 {
            let x = i as f32 / 65536.0;
            assert!((encode(x) - encode_exact(x)).abs() < 0.00001);
            assert!((decode(4.0 * x) - decode_exact(4.0 * x)).abs() < 0.00001);
        }
    }

    #[test]
    fn stripe_boundaries_match_direct_exponential_weights() {
        for (w, h, radius) in [(1, 1, 96), (7, 1, 3), (1, 49, 1), (5, 97, 12), (4, 144, 96)] {
            let q = diffusion_decay(radius);
            let src: Vec<Pixel> = (0..w * h)
                .map(|i| {
                    let a = (i % 5) as f32 / 4.;
                    [a * (i % 11) as f32 / 4., a * 0.8, a * 0.2, a]
                })
                .collect();
            for perceptual in [false, true] {
                let mut pixels = src.clone();
                let filter = Diffusion { decay: q, k: [0.2, 0.7, 0.1], threshold: 0.32, knee: 0.18, tint: [1.0, 0.2, 0.0], perceptual };
                filter.apply(&mut pixels, w, &|| false).unwrap();
                let norm = f64::from((1. - q) / (1. + q)).powi(2);
                let light: Vec<_> = src.iter().map(|p| filter.extract(*p)).collect();
                for (i, px) in pixels.iter().enumerate() {
                    let mut sum = [0.0; 3];
                    for (j, color) in light.iter().enumerate() {
                        let distance = (i % w).abs_diff(j % w) + (i / w).abs_diff(j / w);
                        let weight = norm * f64::from(q).powi(distance as i32);
                        for c in 0..3 {
                            sum[c] += f64::from(color[c]) * weight;
                        }
                    }
                    let mut expected = src[i];
                    filter.add(&mut expected, sum.map(|v| v as f32));
                    assert_eq!(src[i][3], px[3]);
                    assert_eq!(src[i][2], px[2]);
                    for c in 0..3 {
                        assert!((px[c] - expected[c]).abs() < 0.00002, "{w} x {h} · {i} · {px:?} != {expected:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn refuses_interrupted_sweeps_and_preserves_black_and_zero_alpha() {
        let filter = Diffusion { decay: diffusion_decay(12), k: [0.2, 0.7, 0.1], threshold: 0.5, knee: 0.0, tint: [2.; 3], perceptual: true };
        let mut pixels = vec![[0.; 4]; 200];
        filter.apply(&mut pixels, 2, &|| false).unwrap();
        assert!(pixels.iter().all(|p| *p == [0.; 4]));
        let calls = std::cell::Cell::new(0);
        assert!(
            filter
                .apply(&mut pixels, 2, &|| {
                    calls.set(calls.get() + 1);
                    calls.get() > 110
                })
                .is_err()
        );
        let mut p = [0.5, 0.1, 0.2, 1.0];
        filter.add(&mut p, [0.; 3]);
        assert_eq!(p, [0.5, 0.1, 0.2, 1.0]);
    }
}
