//! Opt-in full-rectangle previews. Only a kit-issued compute plan reaches the driver.
use craft_plugin_review::recipe::ComputePlan;
use pollster::block_on;
use std::{
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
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

    fn run(&self, plan: &ComputePlan, input: &[u8], reference: Option<&[u8]>, stop: &AtomicBool) -> Option<Vec<u8>> {
        let (device, queue) = (&self.device, &self.queue);
        let (_, pipeline) = self.last.as_ref()?;
        let n = plan.byte_len() as u64;
        let buffer = |size, usage| device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage, mapped_at_creation: false });
        let upload = |bytes: &[u8], usage| {
            let b = buffer(bytes.len() as u64, usage | Usage::COPY_DST);
            queue.write_buffer(&b, 0, bytes);
            b
        };
        let src = upload(input, Usage::STORAGE);
        let dst = buffer(n, Usage::STORAGE | Usage::COPY_SRC);
        let params = upload(plan.uniforms(), Usage::UNIFORM);
        let layer = reference.map(|bytes| upload(bytes, Usage::STORAGE));
        let readback = buffer(n, Usage::MAP_READ | Usage::COPY_DST);
        let mut entries = vec![
            wgpu::BindGroupEntry { binding: 0, resource: src.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: dst.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: params.as_entire_binding() },
        ];
        if let Some(b) = &layer {
            entries.push(wgpu::BindGroupEntry { binding: 3, resource: b.as_entire_binding() });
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
        let submission = queue.submit([encoder.finish()]);
        let slice = readback.slice(..);
        let (tx, rx) = mpsc::sync_channel(1);
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        device.poll(wgpu::PollType::Wait { submission_index: Some(submission), timeout: Some(Duration::from_secs(2)) }).ok()?;
        rx.try_recv().ok()?.ok()?;
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        let values = slice.get_mapped_range().ok()?;
        if values.len() != input.len() || values.chunks_exact(4).zip(input.chunks_exact(4)).any(|(out, p)| out[3] != p[3] || (p[3] == 0 && out != p))
        {
            return None;
        }
        let output = values.to_vec();
        drop(values);
        readback.unmap();
        Some(output)
    }
}

pub fn preview(plan: &ComputePlan, input: &[[u8; 4]], reference: Option<&[[u8; 4]]>, stop: &AtomicBool) -> Option<Vec<u8>> {
    if input.len() * 4 != plan.byte_len()
        || reference.is_some() != plan.reference()
        || reference.is_some_and(|r| r.len() != input.len())
        || stop.load(Ordering::Relaxed)
    {
        return None;
    }
    let mut state = RENDERER.try_lock().ok()?;
    if state.is_none() {
        *state = Some(Renderer::open()?);
    }
    let gpu = state.as_mut()?;
    gpu.prepare(plan)?;
    if stop.load(Ordering::Relaxed) {
        return None;
    }
    let result = checked(&gpu.device, || gpu.run(plan, input.as_flattened(), reference.map(|p| p.as_flattened()), stop)).flatten();
    if result.is_none() && !stop.load(Ordering::Relaxed) {
        *state = None;
    }
    result
}
