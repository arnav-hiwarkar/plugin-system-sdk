//! A native host backend for the kit's bounded pixel programs.
use craft_field::ComputePlan;
use craft_plugin_lab::portrait::{PixelAccelerator, PixelInputs};
use pollster::block_on;
use std::{
    sync::{Mutex, mpsc},
    time::{Duration, Instant},
};
use wgpu::{BufferUsages as Usage, Device, Queue};

struct Renderer {
    device: Device,
    queue: Queue,
    last: Option<(String, wgpu::ComputePipeline)>,
}

static RENDERER: Mutex<Option<Renderer>> = Mutex::new(None);

fn checked<T>(device: &Device, f: impl FnOnce() -> T) -> Option<T> {
    let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
    let invalid = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let value = f();
    let errors = [block_on(invalid.pop()), block_on(internal.pop()), block_on(memory.pop())];
    errors.into_iter().all(|e| e.is_none()).then_some(value)
}

impl Renderer {
    fn open() -> Option<Self> {
        if wgpu::Instance::enabled_backend_features().is_empty() {
            return None;
        }
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = block_on(instance.request_adapter(&Default::default())).ok()?;
        let (device, queue) = block_on(adapter.request_device(&Default::default())).ok()?;
        Some(Self { device, queue, last: None })
    }

    fn prepare(&mut self, plan: &ComputePlan) -> Option<()> {
        let device = &self.device;
        if self.last.as_ref().is_none_or(|(key, _)| key != plan.wgsl()) {
            let module = checked(device, || {
                device.create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("Craft pixel math"),
                    source: wgpu::ShaderSource::Wgsl(plan.wgsl().into()),
                })
            })?;
            let pipeline = checked(device, || {
                device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some("Portrait preview"),
                    layout: None,
                    module: &module,
                    entry_point: Some("shade"),
                    compilation_options: Default::default(),
                    cache: None,
                })
            })?;
            self.last = Some((plan.wgsl().to_owned(), pipeline));
        }
        Some(())
    }

    fn upload(&self, bytes: usize, stop: &dyn Fn() -> bool, pixel: impl Fn(usize) -> [u8; 4]) -> Option<wgpu::Buffer> {
        let b =
            self.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: bytes as u64, usage: Usage::STORAGE, mapped_at_creation: true });
        {
            let mut mapping = b.get_mapped_range_mut(..).ok()?;
            if mapping.len() != bytes {
                return None;
            }
            let mut scratch = [[0u8; 4]; 4096];
            for start in (0..bytes / 4).step_by(scratch.len()) {
                if stop() {
                    return None;
                }
                let count = scratch.len().min(bytes / 4 - start);
                let chunk = &mut scratch[..count];
                for (i, out) in chunk.iter_mut().enumerate() {
                    *out = pixel(start + i);
                }
                mapping.slice(start * 4..(start + count) * 4).copy_from_slice(chunk.as_flattened());
            }
        }
        b.unmap();
        Some(b)
    }

    fn run(&self, plan: &ComputePlan, input: PixelInputs<'_>, stop: &dyn Fn() -> bool) -> Option<Vec<u8>> {
        let (device, queue) = (&self.device, &self.queue);
        let (_, pipeline) = self.last.as_ref()?;
        let bytes = plan.byte_len();
        let n = bytes as u64;
        let buffer = |size, usage| device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage, mapped_at_creation: false });
        let selected = |i: usize| input.selection[i] != 0 && input.source[i][3] != 0;
        let src = self.upload(bytes, stop, |i| if selected(i) { input.source[i] } else { [0; 4] })?;
        let layer = if let Some(other) = input.reference {
            Some(self.upload(bytes, stop, |i| if selected(i) && other[i][3] != 0 { other[i] } else { [0; 4] })?)
        } else {
            None
        };
        let layer2 = if let Some(other) = input.second_reference {
            Some(self.upload(bytes, stop, |i| if selected(i) && other[i][3] != 0 { other[i] } else { [0; 4] })?)
        } else {
            None
        };
        let weights = self.upload(bytes, stop, |i| [input.selection[i], input.brush.map_or(255, |b| b[i]), 0, 0])?;
        let dst = buffer(n, Usage::STORAGE | Usage::COPY_SRC);
        let params = buffer(plan.uniforms().len() as u64, Usage::UNIFORM | Usage::COPY_DST);
        queue.write_buffer(&params, 0, plan.uniforms());
        let lattice = plan.lattice().map(|bytes| {
            let b = buffer(bytes.len() as u64, Usage::STORAGE | Usage::COPY_DST);
            queue.write_buffer(&b, 0, bytes);
            b
        });
        let readback = buffer(n, Usage::MAP_READ | Usage::COPY_DST);
        let mut entries = vec![
            wgpu::BindGroupEntry { binding: 4, resource: weights.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 0, resource: src.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: dst.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: params.as_entire_binding() },
        ];
        if let Some(b) = &layer {
            entries.push(wgpu::BindGroupEntry { binding: 3, resource: b.as_entire_binding() });
        }
        if let Some(b) = &layer2 {
            entries.push(wgpu::BindGroupEntry { binding: 5, resource: b.as_entire_binding() });
        }
        if let Some(b) = &lattice {
            entries.push(wgpu::BindGroupEntry { binding: 6, resource: b.as_entire_binding() });
        }
        let group =
            device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &pipeline.get_bind_group_layout(0), entries: &entries });
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: None, timestamp_writes: None });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            let [x, y] = plan.workgroups();
            pass.dispatch_workgroups(x, y, 1);
        }
        encoder.copy_buffer_to_buffer(&dst, 0, &readback, 0, n);
        if stop() {
            return None;
        }
        let submission = queue.submit([encoder.finish()]);
        let slice = readback.slice(..);
        let (tx, rx) = mpsc::sync_channel(1);
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            if stop() || Instant::now() >= deadline {
                return None;
            }
            match device.poll(wgpu::PollType::Wait { submission_index: Some(submission.clone()), timeout: Some(Duration::from_millis(20)) }) {
                Ok(_) => break,
                Err(wgpu::PollError::Timeout) => continue,
                Err(_) => return None,
            }
        }
        rx.try_recv().ok()?.ok()?;
        if stop() {
            return None;
        }
        let values = slice.get_mapped_range().ok()?;
        if values.len() != bytes {
            return None;
        }
        let mut output = Vec::new();
        output.try_reserve_exact(bytes).ok()?;
        for (block, chunk) in values.chunks(16384).enumerate() {
            if stop() {
                return None;
            }
            for (j, rgba) in chunk.chunks_exact(4).enumerate() {
                let i = block * 4096 + j;
                if rgba[3] != if selected(i) { input.source[i][3] } else { 0 } {
                    return None;
                }
            }
            output.extend_from_slice(chunk);
        }
        drop(values);
        readback.unmap();
        Some(output)
    }
}

/// One shared native device. A busy device or unavailable operation defers to the CPU.
pub struct Gpu;

impl PixelAccelerator for Gpu {
    fn preview(&self, plan: &ComputePlan, input: PixelInputs<'_>, stop: &dyn Fn() -> bool) -> Option<Vec<u8>> {
        let n = plan.byte_len() / 4;
        if input.source.len() != n
            || input.selection.len() != n
            || input.brush.is_some_and(|b| b.len() != n)
            || input.second_reference.is_some() != plan.second_reference()
            || input.second_reference.is_some_and(|r| r.len() != n)
            || input.reference.is_some() != plan.reference()
            || input.reference.is_some_and(|r| r.len() != n)
            || stop()
        {
            return None;
        }
        let mut state = RENDERER.try_lock().ok()?;
        if state.is_none() {
            *state = Some(Renderer::open()?);
        }
        let gpu = state.as_mut()?;
        if stop() {
            return None;
        }
        gpu.prepare(plan)?;
        if stop() {
            return None;
        }
        let result = checked(&gpu.device, || gpu.run(plan, input, stop)).flatten();
        if result.is_none() {
            *state = None;
        }
        result
    }
}
