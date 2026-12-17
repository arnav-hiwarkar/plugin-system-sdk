//! A fixed host shader. Ping-pong all optical passes on one device, read only the final plane.
use super::{RENDERER, Renderer, Usage, checked};
use craft_field::optics::{Optics, Pass, Stack};
use std::sync::atomic::Ordering;

type Pixel = [f32; 4];
const SHADER: &str = include_str!("optics.wgsl");

// Seven vec4s of pass parameters and up to four exact grain records.
// The fourth luma word stays zero, providing the shader rounding boundary.
const CONFIG_BYTES: usize = 11 * 16;

fn pointwise(pass: &Pass) -> bool {
    matches!(
        pass,
        Pass::Grain { .. }
            | Pass::Raster { .. }
            | Pass::Crt { split: 0, .. }
            | Pass::Lens {
                bend: 0.,
                fringe: 0.,
                ..
            }
    )
}

// Grain only reads the pixel its invocation owns. Fold consecutive grains
// into the final store, but keep recursive lines on their own schedule.
fn groups(mut passes: &[Pass]) -> impl Iterator<Item = (&Pass, &[Pass])> {
    std::iter::from_fn(move || {
        let (head, rest) = passes.split_first()?;
        let candidates = match head {
            Pass::Diffusion { .. } => &rest[..0],
            Pass::Grain { .. } => passes,
            _ => rest,
        };
        let count = candidates
            .iter()
            .take_while(|p| matches!(p, Pass::Grain { .. }))
            .count();
        let grains = &candidates[..count];
        passes = if matches!(head, Pass::Grain { .. }) {
            &passes[count..]
        } else {
            &rest[count..]
        };
        Some((head, grains))
    })
}

fn grain_words(pass: &Pass) -> Option<[u32; 4]> {
    let &Pass::Grain {
        amount,
        chroma,
        cell,
        seed,
    } = pass
    else {
        return None;
    };
    Some([seed, cell.into(), amount.to_bits(), chroma.to_bits()])
}

fn records(pass: &Pass) -> usize {
    match pass {
        Pass::Diffusion { .. } | Pass::Bloom { .. } | Pass::SoftGlow { .. } => 2,
        _ => 1,
    }
}

// Match the scalar three-stop ramp once per axis position, including
// single-pixel axes. Device reciprocal approximations can move a stop.
fn ramp(colors: [f32; 9], i: usize, n: usize) -> [f32; 3] {
    if n == 1 {
        return [colors[3], colors[4], colors[5]];
    }
    let t = (2 * i) as f32 / (n - 1) as f32;
    let j = usize::from(t >= 1.);
    let f = t - j as f32;
    std::array::from_fn(|c| colors[j * 3 + c] * (1. - f) + colors[j * 3 + 3 + c] * f)
}

// Stream small host tables directly into a mapped buffer. In particular,
// the contour ramp needs no heap allocation or intermediate frame.
fn fill_table(
    buffer: &wgpu::Buffer,
    mut values: impl Iterator<Item = f32>,
    stop: &dyn Fn() -> bool,
) -> Option<()> {
    let mut mapped = buffer.get_mapped_range_mut(..).ok()?;
    let mut scratch = [0u8; 4096];
    for start in (0..mapped.len()).step_by(scratch.len()) {
        if stop() {
            return None;
        }
        let len = scratch.len().min(mapped.len() - start);
        for word in scratch[..len].chunks_exact_mut(4) {
            word.copy_from_slice(&values.next()?.to_le_bytes());
        }
        mapped
            .slice(start..start + len)
            .copy_from_slice(&scratch[..len]);
    }
    values.next().is_none().then_some(())
}

const MAX_APERTURE_RADIUS: u8 = 12;

fn aperture_table(pass: Pass) -> Option<Vec<f32>> {
    let Pass::Aperture {
        radius,
        blades,
        angle,
        aspect,
        ..
    } = pass
    else {
        return None;
    };
    if !(1..=MAX_APERTURE_RADIUS).contains(&radius) {
        return None;
    }
    let r = i32::from(radius);
    let half = std::f64::consts::PI / f64::from(blades.max(1));
    let normals: Vec<_> = (0..blades)
        .map(|i| {
            let a = f64::from(angle).to_radians() + (2. * f64::from(i) + 1.) * half;
            (a.cos(), a.sin())
        })
        .collect();
    let edge = half.cos() + 1e-10;
    let mut table = Vec::with_capacity(1 + 3 * (2 * usize::from(radius) + 1));
    table.push(0.);
    for dy in -r..=r {
        let y = f64::from(dy) / (f64::from(r) * f64::from(aspect));
        let inside = |dx: &i32| {
            let x = f64::from(*dx) / f64::from(r);
            if normals.is_empty() {
                x * x + y * y <= 1. + 1e-10
            } else {
                normals.iter().all(|(u, v)| x * u + y * v <= edge)
            }
        };
        if let Some(lo) = (-r..=r).find(inside) {
            let hi = (lo..=r).rev().find(inside)?;
            table[0] += (hi - lo + 1) as f32;
            table.extend([dy as f32, -hi as f32, (1 - lo) as f32]);
        }
    }
    (table[0] > 0.).then_some(table)
}

fn active(pass: &Pass) -> bool {
    match *pass {
        Pass::Aperture { gain, tint, .. }
        | Pass::Diffusion { gain, tint, .. }
        | Pass::Bloom { gain, tint, .. }
        | Pass::SoftGlow { gain, tint, .. }
        | Pass::Outline { gain, tint, .. } => tint.map(|c| c * gain) != [0.; 3],
        Pass::Grain { amount, .. } | Pass::Kernel { amount, .. } => amount != 0.,
        Pass::Lens {
            bend,
            fringe,
            shade,
        } => [bend, fringe, shade] != [0.; 3],
        Pass::Contour { .. } | Pass::Crt { .. } | Pass::Raster { .. } => true,
    }
}

pub(super) fn dispatch(
    passes: &[Pass],
    luma: [f32; 3],
    width: usize,
    scale: f32,
    linear: &[Pixel],
    stop: &dyn Fn() -> bool,
) -> Option<Vec<Pixel>> {
    if width == 0
        || linear.len() > 2_097_152
        || !linear.len().is_multiple_of(width)
        || passes.len() > 4
        || stop()
    {
        return None;
    }
    let height = linear.len() / width;
    Stack::admit(width, height).ok()?;
    let mut plan = Optics {
        version: 7,
        passes: passes.to_vec(),
    };
    plan.validate().ok()?;
    plan.passes.retain(active);
    let passes = plan.passes.as_slice();
    if passes.is_empty() {
        return None;
    }
    if passes
        .iter()
        .any(|p| matches!(p, Pass::Aperture { radius, .. } if *radius > MAX_APERTURE_RADIUS))
    {
        return None;
    }
    let taps: usize = passes
        .iter()
        .map(|pass| match pass {
            Pass::Aperture { radius, .. } => 8 * (2 * usize::from(*radius) + 1).pow(2),
            Pass::Diffusion { perceptual, .. } => {
                if *perceptual {
                    32
                } else {
                    8
                }
            }
            Pass::SoftGlow { radius, .. } | Pass::Bloom { radius, .. } => {
                4 * usize::from(*radius) + 2
            }
            Pass::Lens { .. } => 12,
            Pass::Grain { .. } => 4,
            Pass::Kernel { .. } => 9,
            Pass::Outline { .. } | Pass::Contour { .. } => 13,
            Pass::Crt { .. } => 3,
            Pass::Raster { .. } => 1,
        })
        .sum();
    if passes
        .iter()
        .any(|pass| matches!(pass, Pass::Diffusion { .. }))
        && width.max(height) > 4096
    {
        return None;
    }
    if taps > (128 * 1024 * 1024) / linear.len() {
        return None;
    }
    let mut state = RENDERER.try_lock().ok()?;
    let gpu = Renderer::acquire(&mut state)?;
    if stop() {
        return None;
    }
    gpu.prepare(SHADER)?;
    if stop() {
        return None;
    }
    let device = gpu.device.clone();
    let result = checked(&device, || {
        gpu.run_optics(passes, luma, [width, height], scale, linear, stop)
    });
    if result.is_none() || gpu.lost.load(Ordering::Acquire) {
        *state = None;
        return None;
    }
    result.flatten().filter(|_| !stop())
}

impl Renderer {
    fn run_optics(
        &mut self,
        passes: &[Pass],
        luma: [f32; 3],
        [width, height]: [usize; 2],
        scale: f32,
        linear: &[Pixel],
        stop: &dyn Fn() -> bool,
    ) -> Option<Vec<Pixel>> {
        let bytes = linear.len() * 16;
        let device = &self.device;
        let super::Program {
            pipeline, layout, ..
        } = self.pipelines.front()?;
        let create = |size: usize, usage, mapped_at_creation| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: size as u64,
                usage: if mapped_at_creation {
                    Self::upload_usage(device, usage)
                } else {
                    usage
                },
                mapped_at_creation,
            })
        };
        let usage = Usage::STORAGE | Usage::COPY_SRC;
        // Pointwise stacks write the private upload in place. The shared
        // pipeline still needs a distinct, valid destination binding.
        let in_place = passes.iter().all(pointwise);
        let (scratch, reservation) = if in_place {
            (create(16, usage, false), None)
        } else {
            match self
                .optical_scratch
                .take()
                .filter(|(buffer, _)| buffer.size() >= bytes as u64)
            {
                Some((buffer, claim)) => (buffer, Some(claim)),
                None => (
                    create(bytes, usage | Usage::COPY_DST, false),
                    super::Reservation::claim(bytes),
                ),
            }
        };
        let planes = [create(bytes, usage, true), scratch];
        {
            let mut map = planes[0].get_mapped_range_mut(..).ok()?;
            if map.len() != bytes {
                return None;
            }
            let mut scratch = [0u8; 16384];
            for (i, values) in linear.chunks(1024).enumerate() {
                if stop() {
                    return None;
                }
                let chunk = &mut scratch[..values.len() * 16];
                for (dst, v) in chunk.chunks_exact_mut(4).zip(values.as_flattened()) {
                    dst.copy_from_slice(&v.to_le_bytes());
                }
                let start = i * scratch.len();
                map.slice(start..start + values.len() * 16)
                    .copy_from_slice(&scratch[..values.len() * 16]);
            }
        }

        let mut encoder = device.create_command_encoder(&Default::default());
        let mut current = 0;
        // One private table at most per logical pass. Keep them mapped
        // until submission so cancellation leaves no queued private uploads.
        let mut tables: [Option<wgpu::Buffer>; 4] = Default::default();

        let stride = device.limits().min_uniform_buffer_offset_alignment as usize;
        let stride = CONFIG_BYTES.next_multiple_of(stride.max(1));
        let uniform = create(
            stride * groups(passes).map(|(p, _)| records(p)).sum::<usize>(),
            Usage::UNIFORM,
            true,
        );
        {
            let mut mapping = uniform.get_mapped_range_mut(..).ok()?;
            // Each dispatch remains a separate usage scope. Keep the pipeline
            // bound across the chain, including both recursive line directions.
            let mut compute = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: None,
                timestamp_writes: None,
            });
            compute.set_pipeline(pipeline);
            let mut offset = 0;
            for (&pass, grains) in groups(passes) {
                let mut record = |op: u32,
                                  radius: u32,
                                  args: [f32; 3],
                                  tint: [f32; 3],
                                  weights: [f32; 9]|
                 -> Option<()> {
                    if stop() {
                        return None;
                    }
                    let mut values = [0u32; CONFIG_BYTES / 4];
                    values[..4].copy_from_slice(&[width as u32, height as u32, op, radius]);
                    for (i, data) in [args, tint, luma].into_iter().enumerate() {
                        values[4 + i * 4..7 + i * 4].copy_from_slice(&data.map(f32::to_bits));
                    }
                    for (i, row) in weights.as_chunks::<3>().0.iter().enumerate() {
                        values[16 + i * 4..19 + i * 4].copy_from_slice(&row.map(f32::to_bits));
                    }
                    values[7] = if in_place { 1.0f32.to_bits() } else { 0 };
                    if !matches!(op, 0 | 6 | 8) {
                        for (slot, grain) in values[28..].chunks_exact_mut(4).zip(grains) {
                            slot.copy_from_slice(&grain_words(grain)?);
                        }
                    }
                    mapping
                        .slice(offset..offset + CONFIG_BYTES)
                        .copy_from_slice(values.map(u32::to_le_bytes).as_flattened());
                    let config = wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &uniform,
                        offset: offset as u64,
                        size: wgpu::BufferSize::new(CONFIG_BYTES as u64),
                    });
                    offset += stride;
                    let mask = if (op == 8 || op == 9) && radius == 1 {
                        if self.diffusion_response.get().is_none() {
                            let table = craft_field::optics::diffusion_response();
                            let buffer = create(table.len() * 4, Usage::STORAGE, true);
                            fill_table(&buffer, table.iter().copied(), stop)?;
                            buffer.unmap();
                            self.diffusion_response.set(buffer).ok()?;
                        }
                        self.diffusion_response.get()?
                    } else if matches!(op, 3 | 5 | 12 | 13) {
                        use craft_field::optics::ScanPattern;
                        let table = if op == 13 {
                            let chords = aperture_table(pass)?;
                            let buffer = create(chords.len() * 4, Usage::STORAGE, true);
                            fill_table(&buffer, chords.into_iter(), stop)?;
                            buffer
                        } else if op == 12 {
                            let n = if radius & 1 == 0 { width } else { height };
                            let buffer = create(n * 12, Usage::STORAGE, true);
                            fill_table(&buffer, (0..n).flat_map(|i| ramp(weights, i, n)), stop)?;
                            buffer
                        } else if op == 5 {
                            let rows = ScanPattern::raster_rows(
                                [width, height],
                                radius as u16,
                                args[0],
                                args[1],
                                args[2],
                            )
                            .ok()?;
                            let buffer = create(rows.len() * 4, Usage::STORAGE, true);
                            fill_table(&buffer, rows.into_iter(), stop)?;
                            buffer
                        } else {
                            let pattern = ScanPattern::new(
                                [width, height],
                                radius as usize,
                                args[0],
                                args[1],
                                scale,
                            )
                            .ok()?;
                            let buffer = create(
                                (pattern.columns.len() * 3 + pattern.rows.len()) * 4,
                                Usage::STORAGE,
                                true,
                            );
                            fill_table(
                                &buffer,
                                pattern.columns.into_iter().flatten().chain(pattern.rows),
                                stop,
                            )?;
                            buffer
                        };
                        let slot = tables.iter_mut().find(|slot| slot.is_none())?;
                        &*slot.insert(table)
                    } else {
                        self.empty_pattern
                            .get_or_init(|| create(4, Usage::STORAGE, false))
                    };
                    let plane = |index: usize| {
                        wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &planes[index],
                            offset: 0,
                            size: wgpu::BufferSize::new(planes[index].size().min(bytes as u64)),
                        })
                    };
                    let entries = [
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: plane(current),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: plane(1 - current),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: config,
                        },
                        wgpu::BindGroupEntry {
                            binding: 3,
                            resource: mask.as_entire_binding(),
                        },
                    ];
                    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: None,
                        layout,
                        entries: &entries,
                    });
                    compute.set_bind_group(0, &group, &[]);
                    if op == 8 || op == 9 {
                        let lines = if op == 8 { height } else { width };
                        compute.dispatch_workgroups(1, lines.div_ceil(64) as u32, 1);
                    } else {
                        compute.dispatch_workgroups(
                            width.div_ceil(8) as u32,
                            height.div_ceil(8) as u32,
                            1,
                        );
                    }
                    if !in_place {
                        current = 1 - current;
                    }
                    Some(())
                };

                match pass {
                    Pass::Aperture {
                        radius,
                        threshold,
                        knee,
                        gain,
                        tint,
                        ..
                    } => record(
                        13,
                        radius.into(),
                        [threshold, knee, 0.],
                        tint.map(|v| v * gain),
                        [0.; 9],
                    )?,
                    Pass::Diffusion {
                        radius,
                        threshold,
                        knee,
                        gain,
                        tint,
                        perceptual,
                    } => {
                        let args = [
                            threshold,
                            knee,
                            craft_field::optics::diffusion_decay(radius),
                        ];
                        record(8, u32::from(perceptual), args, [0.0; 3], [0.0; 9])?;
                        record(
                            9,
                            u32::from(perceptual),
                            args,
                            tint.map(|v| v * gain),
                            [0.0; 9],
                        )?;
                    }
                    Pass::SoftGlow {
                        radius,
                        threshold,
                        knee,
                        gain,
                        tint,
                    }
                    | Pass::Bloom {
                        radius,
                        threshold,
                        knee,
                        gain,
                        tint,
                    } => {
                        let op = if matches!(pass, Pass::SoftGlow { .. }) {
                            6
                        } else {
                            0
                        };
                        record(
                            op,
                            radius.into(),
                            [threshold, knee, 0.0],
                            [0.0; 3],
                            [0.0; 9],
                        )?;
                        record(
                            op + 1,
                            radius.into(),
                            [0.0; 3],
                            tint.map(|v| v * gain),
                            [0.0; 9],
                        )?;
                    }
                    Pass::Lens {
                        bend,
                        fringe,
                        shade,
                    } => record(
                        10,
                        0,
                        [(bend * 2048.).round(), (fringe * 128.).round(), shade],
                        [0.; 3],
                        [0.; 9],
                    )?,
                    Pass::Grain { .. } => record(11, 0, [0.; 3], [0.; 3], [0.; 9])?,
                    Pass::Contour {
                        threshold,
                        softness,
                        gain,
                        colors,
                        vertical,
                        alpha_edges,
                        background,
                    } => {
                        let flags = u32::from(vertical) | (u32::from(alpha_edges) << 1);
                        let palette = std::array::from_fn(|i| colors[i / 3][i % 3] * gain);
                        record(
                            12,
                            flags,
                            [threshold, softness, background],
                            [0.; 3],
                            palette,
                        )?;
                    }
                    Pass::Outline {
                        threshold,
                        softness,
                        gain,
                        tint,
                    } => record(
                        2,
                        1,
                        [threshold, softness, 0.0],
                        tint.map(|v| v * gain),
                        [0.0; 9],
                    )?,
                    Pass::Raster {
                        lines,
                        depth,
                        phase,
                        gain,
                    } => record(5, lines.into(), [depth, phase, gain], [0.0; 3], [0.0; 9])?,
                    Pass::Crt {
                        pitch,
                        scan,
                        grille,
                        split,
                    } => record(
                        3,
                        pitch.into(),
                        [scan, grille, split as f32],
                        [0.0; 3],
                        [0.0; 9],
                    )?,
                    Pass::Kernel {
                        weights,
                        amount,
                        gain,
                        bias,
                    } => record(4, 1, [amount, gain, bias], [0.0; 3], weights)?,
                }
            }
        }
        if stop() {
            return None;
        }
        let back = create(bytes, Usage::MAP_READ | Usage::COPY_DST, false);
        encoder.copy_buffer_to_buffer(&planes[current], 0, &back, 0, bytes as u64);
        if reservation.is_some() {
            // Only this prefix was bound. A larger tail was cleared on the
            // previous submission and is still covered by its original claim.
            encoder.clear_buffer(&planes[1], 0, Some(bytes as u64));
        }
        // On discrete devices unmapping a mapped-at-creation buffer can
        // enqueue a staging copy. Commit the private image only once the
        // entire chain is ready, immediately before its single submission.
        if stop() {
            return None;
        }
        for table in tables.iter().flatten() {
            table.unmap();
        }
        uniform.unmap();
        planes[0].unmap();
        let output = self.submit_read(encoder, &back, bytes, stop, |data| {
            decode_plane(data, linear.len(), stop)
        })?;
        let [_, cleared] = planes;
        if let Some(claim) = reservation {
            self.optical_scratch = Some((cleared, claim));
        }
        Some(output)
    }
}

fn decode_plane(data: &[u8], pixels: usize, stop: &dyn Fn() -> bool) -> Option<Vec<Pixel>> {
    if data.len() != pixels.checked_mul(16)? {
        return None;
    }
    if stop() {
        return None;
    }
    let mut output = Vec::new();
    output.try_reserve_exact(pixels).ok()?;
    for (index, chunk) in data.chunks(16384).enumerate() {
        if index != 0 && stop() {
            return None;
        }
        let words = chunk.as_chunks::<4>().0;
        output.extend(
            words
                .as_chunks::<4>()
                .0
                .iter()
                .map(|channels| channels.map(f32::from_le_bytes)),
        );
    }
    (!stop()).then_some(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iris(radius: u8, blades: u8) -> Pass {
        Pass::Aperture {
            radius,
            threshold: 0.32,
            knee: 0.115,
            gain: 1.7,
            tint: [1., 0.75, 0.41],
            blades,
            angle: 33.,
            aspect: 0.7,
        }
    }

    #[test]
    fn aperture_chords_include_full_area_and_reverse_offsets() {
        let circle = Pass::Aperture {
            radius: 2,
            threshold: 0.,
            knee: 0.,
            gain: 1.,
            tint: [1.; 3],
            blades: 0,
            angle: 0.,
            aspect: 1.,
        };
        assert_eq!(
            aperture_table(circle).unwrap(),
            [
                13., -2., 0., 1., -1., -1., 2., 0., -2., 3., 1., -1., 2., 2., 0., 1.
            ]
        );
        let triangle = aperture_table(iris(12, 3)).unwrap();
        assert!(
            triangle[1..]
                .chunks_exact(3)
                .any(|line| line[1] + line[2] != 1.)
        );
        assert!(aperture_table(iris(13, 3)).is_none());
    }

    #[cfg(feature = "raster")]
    #[test]
    fn aperture_requires_verified_path() {
        use craft_plugin_lab::portrait::PixelAccelerator;
        assert!(
            crate::Gpu
                .optics(&[iris(3, 5)], [1., 0., 0.], 2, &[[1.; 4]; 4], &|| false)
                .is_none()
        );
    }

    #[test]
    fn aperture_excess_work_keeps_cpu_pixels() {
        use craft_field::optics::Primaries;
        for (side, radius) in [(9, 13), (164, 12)] {
            let stack = Optics {
                version: 7,
                passes: vec![iris(radius, 5)],
            }
            .bind(None, 1., 1., 1.)
            .unwrap();
            let read = |i| {
                if i == 0usize {
                    [1.; 4]
                } else {
                    [0., 0., 0., 1.]
                }
            };
            let expected = stack
                .render(side, side, 1., Primaries::Rec709, read, || false)
                .unwrap();
            let report = crate::Gpu::comparison();
            let actual = stack
                .render_checked(
                    [side, side],
                    1.,
                    Primaries::Rec709,
                    read,
                    || false,
                    Some(&report),
                )
                .unwrap();
            assert!(
                report.report().starts_with("CPU fallback on 1 frame"),
                "{}",
                report.report()
            );
            assert!(actual[1][0] > 0.);
            assert!(
                actual
                    .iter()
                    .zip(expected)
                    .all(|(a, b)| a.map(f32::to_bits) == b.map(f32::to_bits))
            );
        }
    }

    #[test]
    #[ignore = "requires a Metal or Vulkan adapter"]
    fn aperture_device_matches_before_strength() {
        use craft_field::optics::Primaries;
        for (w, h, radius, blades, scale, sparse) in [
            (53, 37, 12, 0, 1., true),
            (43, 29, 6, 3, 1., false),
            (1, 51, 8, 12, 1., false),
            (67, 1, 7, 5, 1., true),
            (49, 35, 24, 7, 0.25, false),
        ] {
            let mut passes = vec![iris(radius, blades)];
            if blades == 7 {
                passes.push(grain(19));
            }
            let stack = Optics { version: 7, passes }
                .bind(None, 1., 1., 0.625)
                .unwrap();
            let read = |i: usize| {
                if sparse {
                    let v = if i == 0 || i == w * h / 2 {
                        2.
                    } else {
                        (i % 71) as f32 / 400.
                    };
                    return [v, v, v, 1.];
                }
                let a = (i % 18) as f32 / 17.;
                let channel = |step: usize| a * ((i * step + i / w) % 997) as f32 / 997.;
                [channel(137), channel(43), channel(271), a]
            };
            let expected = stack
                .render(w, h, scale, Primaries::DisplayP3, read, || false)
                .unwrap();
            assert!(expected.iter().enumerate().any(|(i, p)| p[0] > read(i)[0]));
            let report = crate::Gpu::comparison();
            let actual = stack
                .render_checked(
                    [w, h],
                    scale,
                    Primaries::DisplayP3,
                    read,
                    || false,
                    Some(&report),
                )
                .unwrap();
            assert!(
                report
                    .report()
                    .starts_with("GPU · 1 frame samples matched CPU exactly"),
                "{w}x{h}, blades {blades}: {}",
                report.report()
            );
            assert!(
                actual
                    .iter()
                    .zip(expected)
                    .all(|(a, b)| a.map(f32::to_bits) == b.map(f32::to_bits))
            );
        }
    }

    fn grain(seed: u32) -> Pass {
        Pass::Grain {
            amount: 0.173,
            chroma: 0.41,
            cell: 7,
            seed,
        }
    }

    #[test]
    fn grain_groups_preserve_order_and_full_seed_bits() {
        let passes = [grain(0), grain(1), grain(2), grain(u32::MAX)];
        let mut plan = groups(&passes);
        let (head, tail) = plan.next().unwrap();
        assert_eq!(*head, passes[0]);
        assert_eq!(tail, &passes);
        assert!(plan.next().is_none());
        assert_eq!(
            grain_words(&tail[3]),
            Some([u32::MAX, 7, 0.173f32.to_bits(), 0.41f32.to_bits()])
        );
        assert!(passes.iter().all(pointwise));
    }

    #[test]
    fn neighbors_and_recursive_lines_keep_dispatch_boundaries() {
        let lens = Pass::Lens {
            bend: 0.3,
            fringe: 0.2,
            shade: 0.1,
        };
        let diffusion = Pass::Diffusion {
            radius: 5,
            threshold: 0.,
            knee: 0.,
            gain: 1.,
            tint: [1.; 3],
            perceptual: false,
        };
        let passes = [lens, grain(0), diffusion, grain(2)];
        let plan: Vec<_> = groups(&passes).collect();
        assert_eq!(
            plan,
            vec![
                (&lens, &passes[1..2]),
                (&diffusion, &passes[2..2]),
                (&passes[3], &passes[3..])
            ]
        );
        assert_eq!(plan.iter().map(|(p, _)| records(p)).sum::<usize>(), 4);
        assert!(!pointwise(&lens));
        assert!(pointwise(&Pass::Lens {
            bend: 0.,
            fringe: 0.,
            shade: 0.7
        }));
        let crt = |split| Pass::Crt {
            pitch: 3,
            scan: 0.1,
            grille: 0.5,
            split,
        };
        assert!(pointwise(&crt(0)));
        assert!(!pointwise(&crt(1)));
    }

    #[test]
    fn bloom_then_grain_uses_two_records_and_one_final_store() {
        let bloom = Pass::Bloom {
            radius: 4,
            threshold: 0.,
            knee: 0.,
            gain: 1.,
            tint: [1.; 3],
        };
        let passes = [bloom, grain(2), grain(3)];
        let plan: Vec<_> = groups(&passes).collect();
        assert_eq!(plan, vec![(&bloom, &passes[1..])]);
        assert_eq!(records(plan[0].0), 2);
    }

    #[test]
    fn contour_ramp_preserves_stops_and_single_axis_center() {
        let colors = [1., 0., 0., 0., 1., 0., 0., 0., 1.];
        assert_eq!(ramp(colors, 0, 1), [0., 1., 0.]);
        assert_eq!(ramp(colors, 0, 5), [1., 0., 0.]);
        assert_eq!(ramp(colors, 2, 5), [0., 1., 0.]);
        assert_eq!(ramp(colors, 3, 5), [0., 0.5, 0.5]);
        assert_eq!(ramp(colors, 4, 5), [0., 0., 1.]);
    }

    #[test]
    fn readback_is_bit_exact_or_discarded_in_full() {
        let bits = [0x80000000u32, 1, 0x3f800001, 0x3f800000];
        let data = bits.map(u32::to_le_bytes).as_flattened().repeat(1025);
        let output = decode_plane(&data, 1025, &|| false).unwrap();
        assert_eq!(output.len(), 1025);
        assert!(output.iter().all(|p| p.map(f32::to_bits) == bits));
        assert!(decode_plane(&data[1..], 1025, &|| false).is_none());
        let calls = std::cell::Cell::new(0);
        assert!(
            decode_plane(&data, 1025, &|| {
                calls.set(calls.get() + 1);
                calls.get() == 2
            })
            .is_none()
        );
        assert_eq!(calls.get(), 2);
    }

    #[test]
    fn cancellation_at_the_end_of_a_partial_readback_discards_the_plane() {
        let data = [0u8; 16 * 17];
        let started = std::cell::Cell::new(false);
        assert!(decode_plane(&data, 17, &|| started.replace(true)).is_none());
    }

    fn signed_frames_match_before_strength(gpu: &mut Renderer) {
        use craft_field::optics::Primaries;
        let device = gpu.device.clone();
        let lens = Pass::Lens {
            bend: 0.31,
            fringe: 0.23,
            shade: 0.43,
        };
        let grain = Pass::Grain {
            amount: 0.04,
            chroma: 0.82,
            cell: 3,
            seed: u32::MAX,
        };
        let contour = |alpha_edges| Pass::Contour {
            threshold: 0.05,
            softness: 0.81,
            gain: 1.3,
            colors: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
            background: 0.18,
            alpha_edges,
            vertical: alpha_edges,
        };
        let read = |i: usize| {
            let a = (i % 5) as f32 * 0.25;
            [a * (i % 13) as f32, a * 0.4, -a, a]
        };
        let size = [113, 79];
        for passes in [
            vec![lens],
            vec![grain, lens],
            vec![contour(false)],
            vec![contour(true)],
        ] {
            let stack = Optics { version: 6, passes }
                .bind(None, 1., 1., 1.)
                .unwrap();
            for scale in [1., 0.125] {
                let expected = stack
                    .render(size[0], size[1], scale, Primaries::Rec2020, read, || false)
                    .unwrap();
                let (actual, used) = stack
                    .render_indexed_using(
                        size,
                        scale,
                        Primaries::Rec2020,
                        read,
                        || false,
                        |passes, k, pixels| {
                            checked(&device, || {
                                gpu.run_optics(passes, k, size, scale, pixels, &|| false)
                            })
                            .flatten()
                        },
                    )
                    .unwrap();
                assert!(used, "{:?} at {scale}", stack.passes());
                for (i, (a, b)) in actual.iter().zip(expected).enumerate() {
                    assert_eq!(
                        a.map(f32::to_bits),
                        b.map(f32::to_bits),
                        "{:?} at {scale}, pixel {i}",
                        stack.passes()
                    );
                }
            }
        }
    }

    #[cfg(feature = "raster")]
    fn raster_layout_and_transfers(gpu: &mut Renderer) {
        use craft_field::{Field, Node};
        let device = gpu.device.clone();
        let mut held = None;
        let mut field = Field {
            version: 1,
            nodes: vec![Node::Constant([1., 0., 0.])],
        };
        let mut plan = field.rgba8_compute(3, 1).unwrap().unwrap();
        for channel in [0, 1, 2] {
            let mut rgb = [0.; 3];
            rgb[channel] = 1.;
            field.nodes[0] = Node::Constant(rgb);
            assert!(plan.rebind(&field).unwrap());
            gpu.prepare(plan.wgsl()).unwrap();
            let mut expected = [0u8, 0, 0, 137];
            expected[channel] = 255;
            for retain in [false, true] {
                let mut transient = None;
                let cache = if retain { &mut held } else { &mut transient };
                let inputs = super::super::PixelInputs {
                    source: &[[15, 23, 47, 137], [123, 45, 67, 255], [42, 9, 11, 0]],
                    selection: &[255, 0, 255],
                    brush: None,
                    reference: None,
                    second_reference: None,
                };
                let output = checked(&device, || gpu.run(&plan, inputs, cache, retain, &|| false))
                    .flatten()
                    .unwrap();
                assert_eq!(output, [expected, [0; 4], [0; 4]].as_flattened());
                assert_eq!(cache.is_some(), retain);
            }
            // Promote the other pipeline between frames. Its inferred layout
            // must never be paired with the raster program or vice versa.
            gpu.prepare(SHADER).unwrap();
        }
        let dst = &held.as_ref().unwrap().output;
        let back = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: dst.size(),
            usage: Usage::MAP_READ | Usage::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(dst, 0, &back, 0, dst.size());
        assert_eq!(
            gpu.submit_read(encoder, &back, plan.byte_len(), &|| false, |bytes| Some(
                bytes.iter().all(|&v| v == 0)
            )),
            Some(true)
        );
    }

    #[test]
    #[ignore = "requires a Metal or Vulkan adapter"]
    fn sparse_hdr_glow_matches_before_strength() {
        use craft_field::optics::Primaries;
        let mut gpu = Renderer::open().expect("GPU adapter");
        gpu.prepare(SHADER).expect("compile optics");
        let device = gpu.device.clone();
        let tint = [1., 0.5, 0.25];
        for pass in [
            Pass::Bloom {
                radius: 3,
                threshold: 1.,
                knee: 0.25,
                gain: 2.,
                tint,
            },
            Pass::SoftGlow {
                radius: 3,
                threshold: 1.,
                knee: 0.25,
                gain: 2.,
                tint,
            },
            Pass::Diffusion {
                radius: 3,
                threshold: 1.,
                knee: 0.25,
                gain: 2.,
                tint,
                perceptual: false,
            },
        ] {
            let stack = Optics {
                version: 4,
                passes: vec![pass],
            }
            .bind(None, 1., 1., 1.)
            .unwrap();
            for (w, h) in [(33, 17), (1, 49), (65, 1)] {
                for emitter in [0, w * h / 2, w * h - 1] {
                    let read = |i: usize| {
                        if i == emitter {
                            return [4., 2., -0.125, 0.5];
                        }
                        let a = [0., 0.25, 1., 0.75][i % 4];
                        let v = a * (i % 17) as f32 / 64.;
                        [v, v, v, a]
                    };
                    let expected = stack
                        .render(w, h, 1., Primaries::DisplayP3, read, || false)
                        .unwrap();
                    let (plane, accepted) = stack
                        .render_indexed_using(
                            [w, h],
                            1.,
                            Primaries::DisplayP3,
                            read,
                            || false,
                            |passes, k, pixels| {
                                checked(&device, || {
                                    gpu.run_optics(passes, k, [w, h], 1., pixels, &|| false)
                                })
                                .flatten()
                            },
                        )
                        .unwrap();
                    // Glow acceptance requires exact CPU bits. A silent decline
                    // or a mismatching last pixel must fail this hardware check.
                    assert!(accepted, "{pass:?}, {w}x{h}, emitter {emitter}");
                    assert_eq!(plane.len(), expected.len());
                    for (i, (a, b)) in plane.iter().zip(expected).enumerate() {
                        assert_eq!(
                            a.map(f32::to_bits),
                            b.map(f32::to_bits),
                            "{pass:?}, {w}x{h}, emitter {emitter}, pixel {i}"
                        );
                    }
                    assert!(plane[emitter][0] > 4.);
                    assert!(
                        plane
                            .iter()
                            .enumerate()
                            .any(|(i, p)| i != emitter && p[0] > read(i)[0])
                    );
                }
            }
        }
    }

    fn check_diffusion(
        size: [usize; 2],
        scales: &[f32],
        knee: f32,
        perceptual: bool,
        translucent: bool,
    ) {
        let mut gpu = Renderer::open().expect("GPU adapter");
        gpu.prepare(SHADER).expect("compile optics");
        let device = gpu.device.clone();
        // Saved Aureole at the three midpoint sliders. Unit Strength exposes
        // the unblended proposal and a missing GPU result must fail the test.
        let stack = Optics {
            version: 4,
            passes: vec![Pass::Diffusion {
                radius: 12,
                threshold: 0.5,
                knee,
                gain: 2.,
                tint: [1.; 3],
                perceptual,
            }],
        }
        .bind(None, 1., 1., 1.)
        .unwrap();
        check_pixels(size, scales, translucent, &stack, &mut gpu, &device, false);
        if perceptual && !translucent {
            check_pixels(size, scales, translucent, &stack, &mut gpu, &device, true);
        }
    }

    #[test]
    #[ignore = "requires a real GPU adapter"]
    fn signed_kernel_chain_matches_cpu_bits() {
        let mut gpu = Renderer::open().expect("GPU adapter");
        gpu.prepare(SHADER).expect("compile optics");
        let device = gpu.device.clone();
        let stack = Optics {
            version: 2,
            passes: vec![
                Pass::Kernel {
                    weights: [0., 0.25, 0., 0., 0.5, 0., 0., 0.25, 0.],
                    amount: 1.,
                    gain: 1.,
                    bias: 0.,
                },
                Pass::Kernel {
                    weights: [0., 0., 0., -0.25, 1.5, -0.25, 0., 0., 0.],
                    amount: 1.,
                    gain: 1.,
                    bias: 0.,
                },
            ],
        }
        .bind(None, 1., 1., 1.)
        .unwrap();
        for translucent in [false, true] {
            check_pixels(
                [113, 97],
                &[1.],
                translucent,
                &stack,
                &mut gpu,
                &device,
                false,
            );
        }
    }

    fn check_pixels(
        size: [usize; 2],
        scales: &[f32],
        translucent: bool,
        stack: &craft_field::optics::Stack,
        gpu: &mut Renderer,
        device: &wgpu::Device,
        sparse: bool,
    ) {
        use craft_field::optics::Primaries;
        let [w, h] = size;
        let read = |i: usize| {
            if sparse {
                let value = if i == w * h / 2 + w / 2 {
                    0.94
                } else {
                    ((i % 71) as f32) / 400.
                };
                return [value, value, value, 1.];
            }
            let a = if translucent {
                (i % 18) as f32 / 17.
            } else {
                1.
            };
            let sample = |step: usize| a * ((i * step + i / w) % 997) as f32 / 997.;
            [sample(137), sample(43), sample(271), a]
        };
        for &scale in scales {
            let expected = stack
                .render(w, h, scale, Primaries::Rec709, read, || false)
                .unwrap();
            let (actual, used) = stack
                .render_indexed_using(
                    size,
                    scale,
                    Primaries::Rec709,
                    read,
                    || false,
                    |passes, k, pixels| {
                        checked(device, || {
                            gpu.run_optics(passes, k, size, scale, pixels, &|| false)
                        })
                        .flatten()
                    },
                )
                .unwrap();
            assert!(used, "no optical proposal at {size:?}, scale {scale}");
            assert_eq!(actual.len(), expected.len());
            assert!(expected.iter().enumerate().any(|(i, p)| p[0] > read(i)[0]));
            for (i, (a, b)) in actual.iter().zip(expected).enumerate() {
                assert_eq!(
                    a.map(f32::to_bits),
                    b.map(f32::to_bits),
                    "{size:?}, scale {scale}, pixel {i}, GPU {a:?}, CPU {b:?}"
                );
            }
        }
    }

    #[test]
    #[ignore = "requires a Metal or Vulkan adapter"]
    fn aureole_nonuniform_previews_match_cpu_bits() {
        check_diffusion([384, 216], &[0.2, 0.1, 1.], 0., true, false);
    }

    #[test]
    #[ignore = "requires a Metal or Vulkan adapter"]
    fn aureole_fractional_alpha_and_soft_knee_match_cpu_bits() {
        check_diffusion([113, 97], &[1., 0.2], 0.17, true, true);
        check_diffusion([1, 49], &[1.], 0.17, false, true);
        check_diffusion([65, 1], &[1.], 0.17, true, true);
    }

    // Explicit hardware check. Require a real proposal on each frame so
    // the CPU fallback cannot make an unavailable shader look correct.
    #[test]
    #[ignore = "requires a Metal or Vulkan adapter"]
    fn resident_chain_matches_cpu_and_reused_scratch_is_clear() {
        use craft_field::optics::Primaries;
        let mut gpu = Renderer::open().expect("GPU adapter");
        gpu.prepare(SHADER).expect("compile optics");
        let device = gpu.device.clone();
        let lens = Pass::Lens {
            bend: 0.25,
            fringe: 0.125,
            shade: 0.37,
        };
        let contour = Pass::Contour {
            threshold: 0.125,
            softness: 0.5,
            gain: 0.8,
            colors: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
            vertical: false,
            alpha_edges: true,
            background: 0.62,
        };
        for (w, h, passes) in [
            (37, 29, vec![lens, grain(1), grain(2)]),
            (11, 9, vec![grain(0), grain(u32::MAX), grain(3), grain(4)]),
            (14, 7, vec![contour, grain(17)]),
            (
                9,
                11,
                vec![
                    Pass::Lens {
                        bend: 0.,
                        fringe: 0.,
                        shade: 0.7,
                    },
                    grain(13),
                    Pass::Raster {
                        lines: 12,
                        depth: 0.5,
                        phase: 0.25,
                        gain: 1.,
                    },
                    grain(5),
                ],
            ),
        ] {
            let stack = Optics { version: 6, passes }
                .bind(None, 1., 1., 1.)
                .unwrap();
            let read = |i: usize| {
                let a = if i / w < h / 2 { 0.5 } else { 0.75 };
                [i as f32 * 0.003, -0.17, 0.4, a]
            };
            let expected = stack
                .render(w, h, 1., Primaries::Rec709, read, || false)
                .unwrap();
            let (actual, used) = stack
                .render_indexed_using(
                    [w, h],
                    1.,
                    Primaries::Rec709,
                    read,
                    || false,
                    |passes, k, pixels| {
                        checked(&device, || {
                            gpu.run_optics(passes, k, [w, h], 1., pixels, &|| false)
                        })
                        .flatten()
                    },
                )
                .unwrap();
            assert!(used);
            assert_eq!(actual.len(), expected.len());
            for (i, (a, b)) in actual.iter().zip(expected).enumerate() {
                assert_eq!(
                    a.map(f32::to_bits),
                    b.map(f32::to_bits),
                    "{w}x{h}, pixel {i}"
                );
            }
        }
        // Read the complete retained allocation, including the larger
        // previous frame's tail. The intervening grain stack was in place.
        let (scratch, _) = gpu.optical_scratch.as_ref().unwrap();
        let size = scratch.size();
        assert_eq!(size, 37 * 29 * 16);
        let back = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size,
            usage: Usage::MAP_READ | Usage::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(scratch, 0, &back, 0, size);
        assert_eq!(
            gpu.submit_read(encoder, &back, size as usize, &|| false, |bytes| Some(
                bytes.iter().all(|&v| v == 0)
            )),
            Some(true)
        );
        // Cancellation during upload must never return the borrowed plane
        // to the renderer, even when the previous submission was clean.
        let input = [[0.25; 4]; 16];
        assert!(
            gpu.run_optics(&[lens], [1., 0., 0.], [4, 4], 1., &input, &|| true)
                .is_none()
        );
        assert!(gpu.optical_scratch.is_none());

        // Stop after submission, before the first poll. Do not consume
        // the mapping, and require that a subsequent map still works.
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.clear_buffer(&back, 0, None);
        let cancelled = checked(&device, || {
            gpu.submit_read::<()>(encoder, &back, size as usize, &|| true, |_| {
                panic!("cancelled read")
            })
        });
        assert_eq!(cancelled, Some(None));
        device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_secs(2)),
            })
            .unwrap();
        assert!(!gpu.busy.load(Ordering::Acquire));
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.clear_buffer(&back, 0, None);
        assert_eq!(
            gpu.submit_read(encoder, &back, size as usize, &|| false, |_| Some(())),
            Some(())
        );
        #[cfg(feature = "raster")]
        raster_layout_and_transfers(&mut gpu);
        signed_frames_match_before_strength(&mut gpu);
    }

    #[test]
    fn zero_gain_does_not_disable_contour_background() {
        let mut passes = vec![
            Pass::Outline {
                threshold: 0.,
                softness: 0.1,
                gain: 0.,
                tint: [1.; 3],
            },
            Pass::Grain {
                amount: 0.,
                chroma: 1.,
                cell: 2,
                seed: 1,
            },
            Pass::Contour {
                threshold: 0.,
                softness: 0.1,
                gain: 0.,
                colors: [[1.; 3]; 3],
                vertical: false,
                alpha_edges: false,
                background: 0.5,
            },
            Pass::Bloom {
                radius: 96,
                threshold: 0.,
                knee: 0.,
                gain: 1.,
                tint: [0.; 3],
            },
        ];
        passes.retain(active);
        assert!(matches!(passes.as_slice(), [Pass::Contour { .. }]));
    }
}
