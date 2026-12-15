//! A fixed host shader. Ping-pong all optical passes on one device, read only the final plane.
use super::{RENDERER, Renderer, Usage, checked};
use craft_field::optics::{Optics, Pass, Stack};
use std::sync::atomic::Ordering;

type Pixel = [f32; 4];
const SHADER: &str = include_str!("optics.wgsl");

pub(super) fn dispatch(passes: &[Pass], luma: [f32; 3], width: usize, scale: f32, linear: &[Pixel], stop: &dyn Fn() -> bool) -> Option<Vec<Pixel>> {
    if width == 0 || linear.len() > 2_097_152 || !linear.len().is_multiple_of(width) || passes.len() > 4 || stop() {
        return None;
    }
    let height = linear.len() / width;
    Stack::admit(width, height).ok()?;
    Optics { version: 6, passes: passes.to_vec() }.validate().ok()?;
    let taps: usize = passes
        .iter()
        .map(|pass| match pass {
            Pass::Diffusion { perceptual, .. } => {
                if *perceptual {
                    32
                } else {
                    8
                }
            }
            Pass::SoftGlow { radius, .. } | Pass::Bloom { radius, .. } => 4 * usize::from(*radius) + 2,
            Pass::Lens { .. } => 12,
            Pass::Grain { .. } => 4,
            Pass::Kernel { .. } => 9,
            Pass::Outline { .. } | Pass::Contour { .. } => 13,
            Pass::Crt { .. } => 3,
            Pass::Raster { .. } => 1,
        })
        .sum();
    if passes.iter().any(|pass| matches!(pass, Pass::Diffusion { .. })) && width.max(height) > 4096 {
        return None;
    }
    if taps * linear.len() > 128 * 1024 * 1024 {
        return None;
    }
    let mut state = RENDERER.try_lock().ok()?;
    if state.is_none() {
        *state = Some(Renderer::open()?);
    }
    let gpu = state.as_mut()?;
    if gpu.busy.load(Ordering::Acquire) {
        gpu.device.poll(wgpu::PollType::Poll).ok()?;
        if gpu.busy.load(Ordering::Acquire) {
            return None;
        }
    }
    if stop() {
        return None;
    }
    gpu.prepare(SHADER)?;
    let result = checked(&gpu.device, || gpu.run_optics(passes, luma, [width, height], scale, linear, stop));
    if result.is_none() && !gpu.busy.load(Ordering::Acquire) {
        *state = None;
    }
    result.flatten().filter(|_| !stop())
}

impl Renderer {
    fn run_optics(
        &self,
        passes: &[Pass],
        luma: [f32; 3],
        [width, height]: [usize; 2],
        scale: f32,
        linear: &[Pixel],
        stop: &dyn Fn() -> bool,
    ) -> Option<Vec<Pixel>> {
        let bytes = linear.len() * 16;
        let device = &self.device;
        let (_, pipeline) = self.pipelines.front()?;
        let layout = pipeline.get_bind_group_layout(0);
        let create = |size: usize, usage, mapped_at_creation| {
            device.create_buffer(&wgpu::BufferDescriptor { label: None, size: size as u64, usage, mapped_at_creation })
        };
        let usage = Usage::STORAGE | Usage::COPY_SRC;
        let planes = [create(bytes, usage, true), create(bytes, usage, false)];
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
                map.slice(start..start + values.len() * 16).copy_from_slice(&scratch[..values.len() * 16]);
            }
        }
        planes[0].unmap();
        let back = create(bytes, Usage::MAP_READ | Usage::COPY_DST, false);
        let mut encoder = device.create_command_encoder(&Default::default());
        let mut current = 0;
        let unused = create(4, Usage::STORAGE, false);
        let mut record = |op: u32, radius: u32, args: [f32; 3], tint: [f32; 3], weights: [f32; 9]| -> Option<()> {
            if stop() {
                return None;
            }
            let mut values = [0u32; 28];
            values[..4].copy_from_slice(&[width as u32, height as u32, op, radius]);
            for (i, data) in [args, tint, luma].into_iter().enumerate() {
                values[4 + i * 4..7 + i * 4].copy_from_slice(&data.map(f32::to_bits));
            }
            for (i, row) in weights.as_chunks::<3>().0.iter().enumerate() {
                values[16 + i * 4..19 + i * 4].copy_from_slice(&row.map(f32::to_bits));
            }
            let uniform = create(112, Usage::UNIFORM, true);
            uniform.get_mapped_range_mut(..).ok()?.copy_from_slice(values.map(u32::to_le_bytes).as_flattened());
            uniform.unmap();
            let pattern;
            let mask = if (op == 8 || op == 9) && radius == 1 {
                if self.diffusion_response.get().is_none() {
                    let table = craft_field::optics::diffusion_response();
                    let buffer = create(table.len() * 4, Usage::STORAGE, true);
                    {
                        let mut mapped = buffer.get_mapped_range_mut(..).ok()?;
                        let mut scratch = [0u8; 4096];
                        for (i, chunk) in table.chunks(1024).enumerate() {
                            let len = chunk.len() * 4;
                            for (word, value) in scratch[..len].chunks_exact_mut(4).zip(chunk) {
                                word.copy_from_slice(&value.to_le_bytes());
                            }
                            let offset = i * scratch.len();
                            mapped.slice(offset..offset + len).copy_from_slice(&scratch[..len]);
                        }
                    }
                    buffer.unmap();
                    self.diffusion_response.set(buffer).ok()?;
                }
                self.diffusion_response.get()?
            } else if op == 3 || op == 5 {
                use craft_field::optics::ScanPattern;
                let (columns, rows) = if op == 5 {
                    (Vec::new(), ScanPattern::raster_rows([width, height], radius as u16, args[0], args[1], args[2]).ok()?)
                } else {
                    let pattern = ScanPattern::new([width, height], radius as usize, args[0], args[1], scale).ok()?;
                    (pattern.columns, pattern.rows)
                };
                pattern = create((columns.len() * 3 + rows.len()) * 4, Usage::STORAGE, true);
                {
                    let mut mapped = pattern.get_mapped_range_mut(..).ok()?;
                    let mut offset = 0;
                    let mut scratch = [0u8; 4096];
                    for axis in [columns.as_flattened(), rows.as_slice()] {
                        for chunk in axis.chunks(1024) {
                            if stop() {
                                return None;
                            }
                            let len = chunk.len() * 4;
                            for (word, value) in scratch[..len].chunks_exact_mut(4).zip(chunk) {
                                word.copy_from_slice(&value.to_le_bytes());
                            }
                            mapped.slice(offset..offset + len).copy_from_slice(&scratch[..len]);
                            offset += len;
                        }
                    }
                }
                pattern.unmap();
                &pattern
            } else {
                &unused
            };
            let entries = [&planes[current], &planes[1 - current], &uniform, mask].map(|buf| buf.as_entire_binding());
            let entries =
                entries.into_iter().enumerate().map(|(i, resource)| wgpu::BindGroupEntry { binding: i as u32, resource }).collect::<Vec<_>>();
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &layout, entries: &entries });
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: None, timestamp_writes: None });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            if op == 8 || op == 9 {
                let lines = if op == 8 { height } else { width };
                pass.dispatch_workgroups(1, lines.div_ceil(64) as u32, 1);
            } else {
                pass.dispatch_workgroups(width.div_ceil(8) as u32, height.div_ceil(8) as u32, 1);
            }
            current = 1 - current;
            Some(())
        };
        for &pass in passes {
            match pass {
                Pass::Diffusion { radius, threshold, knee, gain, tint, perceptual } => {
                    let args = [threshold, knee, craft_field::optics::diffusion_decay(radius)];
                    record(8, u32::from(perceptual), args, [0.0; 3], [0.0; 9])?;
                    record(9, u32::from(perceptual), args, tint.map(|v| v * gain), [0.0; 9])?;
                }
                Pass::SoftGlow { radius, threshold, knee, gain, tint } | Pass::Bloom { radius, threshold, knee, gain, tint } => {
                    let op = if matches!(pass, Pass::SoftGlow { .. }) { 6 } else { 0 };
                    record(op, radius.into(), [threshold, knee, 0.0], [0.0; 3], [0.0; 9])?;
                    record(op + 1, radius.into(), [0.0; 3], tint.map(|v| v * gain), [0.0; 9])?;
                }
                Pass::Lens { bend, fringe, shade } => record(10, 0, [(bend * 2048.).round(), (fringe * 128.).round(), shade], [0.; 3], [0.; 9])?,
                Pass::Grain { amount, chroma, cell, seed } => record(11, seed, [amount, chroma, cell as f32], [0.; 3], [0.; 9])?,
                Pass::Contour { threshold, softness, gain, colors, vertical, alpha_edges, background } => {
                    let flags = u32::from(vertical) | (u32::from(alpha_edges) << 1);
                    let palette = std::array::from_fn(|i| colors[i / 3][i % 3] * gain);
                    record(12, flags, [threshold, softness, background], [0.; 3], palette)?;
                }
                Pass::Outline { threshold, softness, gain, tint } => record(2, 1, [threshold, softness, 0.0], tint.map(|v| v * gain), [0.0; 9])?,
                Pass::Raster { lines, depth, phase, gain } => record(5, lines.into(), [depth, phase, gain], [0.0; 3], [0.0; 9])?,
                Pass::Crt { pitch, scan, grille, split } => record(3, pitch.into(), [scan, grille, split as f32], [0.0; 3], [0.0; 9])?,
                Pass::Kernel { weights, amount, gain, bias } => record(4, 1, [amount, gain, bias], [0.0; 3], weights)?,
            }
        }
        if stop() {
            return None;
        }
        encoder.copy_buffer_to_buffer(&planes[current], 0, &back, 0, bytes as u64);
        self.submit_read(encoder, &back, bytes, stop, |data| {
            let mut output = Vec::new();
            output.try_reserve_exact(linear.len()).ok()?;
            for chunk in data.chunks(16384) {
                if stop() {
                    return None;
                }
                for p in chunk.chunks_exact(16) {
                    let mut px = [0.0; 4];
                    for (c, v) in px.iter_mut().zip(p.chunks_exact(4)) {
                        *c = f32::from_le_bytes(v.try_into().ok()?);
                    }
                    output.push(px);
                }
            }
            Some(output)
        })
    }
}
