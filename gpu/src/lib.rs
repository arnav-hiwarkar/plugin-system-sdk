//! A native host backend for the kit's bounded pixel programs.
mod optics;
#[cfg(feature = "raster")]
use craft_field::ComputePlan;
#[cfg(feature = "raster")]
use craft_plugin_lab::portrait::{PixelAccelerator, PixelInputs, PixelWorkspace};
use pollster::block_on;
#[cfg(feature = "raster")]
use std::sync::atomic::AtomicUsize;
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use wgpu::{BufferUsages as Usage, Device, Queue};

struct Renderer {
    device: Device,
    queue: Queue,
    pipelines: std::collections::VecDeque<(String, wgpu::ComputePipeline)>,
    busy: Arc<AtomicBool>,
    diffusion_response: std::sync::OnceLock<wgpu::Buffer>,
    #[cfg(feature = "raster")]
    identity: Arc<()>,
}

#[cfg(feature = "raster")]
const MAX_RETAINED: usize = 48 * 1024 * 1024;
#[cfg(feature = "raster")]
static RETAINED: AtomicUsize = AtomicUsize::new(0);

#[cfg(feature = "raster")]
struct Reservation(usize);

#[cfg(feature = "raster")]
impl Reservation {
    fn claim(bytes: usize) -> Option<Self> {
        RETAINED.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |used| used.checked_add(bytes).filter(|&next| next <= MAX_RETAINED)).ok()?;
        Some(Self(bytes))
    }
}
#[cfg(feature = "raster")]
impl Drop for Reservation {
    fn drop(&mut self) {
        RETAINED.fetch_sub(self.0, Ordering::Relaxed);
    }
}

#[cfg(feature = "raster")]
struct Buffers {
    device: Arc<()>,
    source: wgpu::Buffer,
    layer: Option<wgpu::Buffer>,
    layer2: Option<wgpu::Buffer>,
    plain_weights: Option<wgpu::Buffer>,
    output: wgpu::Buffer,
    readback: wgpu::Buffer,
    params: wgpu::Buffer,
    lut: Option<(Vec<u8>, wgpu::Buffer)>,
    reservation: Option<Reservation>,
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
        Some(Self {
            device,
            queue,
            pipelines: Default::default(),
            busy: Arc::new(AtomicBool::new(false)),
            diffusion_response: Default::default(),
            #[cfg(feature = "raster")]
            identity: Arc::new(()),
        })
    }

    fn prepare(&mut self, shader: &str) -> Option<()> {
        let device = &self.device;
        if let Some(i) = self.pipelines.iter().position(|(key, _)| key == shader) {
            let item = self.pipelines.remove(i)?;
            self.pipelines.push_front(item);
        } else {
            let module = checked(device, || {
                device.create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("Craft pixel math"),
                    source: wgpu::ShaderSource::Wgsl(shader.into()),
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
            if self.pipelines.len() >= 4 {
                self.pipelines.pop_back();
            }
            self.pipelines.push_front((shader.to_owned(), pipeline));
        }
        Some(())
    }

    #[cfg(feature = "raster")]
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

    #[cfg(feature = "raster")]
    fn allocate(&self, plan: &ComputePlan, input: &PixelInputs<'_>, stop: &dyn Fn() -> bool) -> Option<Buffers> {
        let device = &self.device;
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
        Some(Buffers {
            device: self.identity.clone(),
            source: src,
            layer,
            layer2,
            plain_weights: None,
            output: buffer(n, Usage::STORAGE | Usage::COPY_SRC),
            params: buffer(plan.uniforms().len() as u64, Usage::UNIFORM | Usage::COPY_DST),
            readback: buffer(n, Usage::MAP_READ | Usage::COPY_DST),
            lut: None,
            reservation: None,
        })
    }

    fn submit_read<T>(
        &self,
        encoder: wgpu::CommandEncoder,
        readback: &wgpu::Buffer,
        bytes: usize,
        stop: &dyn Fn() -> bool,
        consume: impl FnOnce(&[u8]) -> Option<T>,
    ) -> Option<T> {
        let (device, queue) = (&self.device, &self.queue);
        self.busy.store(true, Ordering::Release);
        let submission = queue.submit([encoder.finish()]);
        let busy = self.busy.clone();
        queue.on_submitted_work_done(move || busy.store(false, Ordering::Release));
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

        let output = consume(&values);
        drop(values);
        readback.unmap();
        output
    }
    #[cfg(feature = "raster")]
    fn run(&self, plan: &ComputePlan, input: PixelInputs<'_>, cache: &mut Option<Buffers>, retain: bool, stop: &dyn Fn() -> bool) -> Option<Vec<u8>> {
        let (device, queue) = (&self.device, &self.queue);
        let (_, pipeline) = self.pipelines.front()?;
        let bytes = plan.byte_len();
        let n = bytes as u64;
        let selected = |i: usize| input.selection[i] != 0 && input.source[i][3] != 0;
        let mut buffers = match cache.take() {
            Some(b)
                if Arc::ptr_eq(&b.device, &self.identity)
                    && b.source.size() == n
                    && b.layer.is_some() == plan.reference()
                    && b.layer2.is_some() == plan.second_reference() =>
            {
                b
            }
            _ => self.allocate(plan, &input, stop)?,
        };
        let src = &buffers.source;
        let layer = &buffers.layer;
        let layer2 = &buffers.layer2;
        let dst = &buffers.output;
        let params = &buffers.params;
        let readback = &buffers.readback;
        let painted;
        let weights = if let Some(brush) = input.brush {
            painted = self.upload(bytes, stop, |i| [input.selection[i], brush[i], 0, 0])?;
            &painted
        } else {
            if buffers.plain_weights.is_none() {
                buffers.plain_weights = Some(self.upload(bytes, stop, |i| [input.selection[i], 255, 0, 0])?);
            }
            buffers.plain_weights.as_ref()?
        };
        let mut update_lut = false;
        let lattice = if let Some(values) = plan.lattice() {
            if buffers.lut.as_ref().is_none_or(|(v, _)| v.as_slice() != values) {
                let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                    label: None,
                    size: values.len() as u64,
                    usage: Usage::STORAGE | Usage::COPY_DST,
                    mapped_at_creation: false,
                });
                buffers.lut = Some((values.to_vec(), buffer));
                update_lut = true;
            }
            Some(&buffers.lut.as_ref()?.1)
        } else {
            None
        };
        if stop() {
            return None;
        }
        let mut entries = vec![
            wgpu::BindGroupEntry { binding: 4, resource: weights.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 0, resource: src.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: dst.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: params.as_entire_binding() },
        ];
        if let Some(b) = layer {
            entries.push(wgpu::BindGroupEntry { binding: 3, resource: b.as_entire_binding() });
        }
        if let Some(b) = layer2 {
            entries.push(wgpu::BindGroupEntry { binding: 5, resource: b.as_entire_binding() });
        }
        if let Some(b) = lattice {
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
        encoder.copy_buffer_to_buffer(dst, 0, readback, 0, n);
        if stop() {
            return None;
        }
        queue.write_buffer(params, 0, plan.uniforms());
        if update_lut {
            let (values, buffer) = buffers.lut.as_ref()?;
            queue.write_buffer(buffer, 0, values);
        }
        let output = self.submit_read(encoder, readback, bytes, stop, |values| {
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

            Some(output)
        })?;
        if retain && !stop() {
            let total =
                bytes * (4 + usize::from(plan.reference()) + usize::from(plan.second_reference())) + plan.uniforms().len() + 2 * 17 * 17 * 17 * 16;
            if buffers.reservation.is_none() {
                buffers.reservation = Reservation::claim(total);
            }
            if buffers.reservation.is_some() {
                *cache = Some(buffers);
            }
        }
        Some(output)
    }
}

/// One shared native device. A busy device or unavailable operation defers to the CPU.
pub struct Gpu;

#[cfg(feature = "raster")]
impl PixelAccelerator for Gpu {
    fn optics(
        &self,
        passes: &[craft_field::optics::Pass],
        luma: [f32; 3],
        width: usize,
        linear: &[[f32; 4]],
        stop: &dyn Fn() -> bool,
    ) -> Option<Vec<[f32; 4]>> {
        optics::dispatch(passes, luma, width, 1.0, linear, stop)
    }

    fn preview(&self, plan: &ComputePlan, input: PixelInputs<'_>, stop: &dyn Fn() -> bool) -> Option<Vec<u8>> {
        Self::dispatch(plan, input, &mut None, false, stop)
    }

    fn preview_held(&self, plan: &ComputePlan, input: PixelInputs<'_>, workspace: &mut PixelWorkspace, stop: &dyn Fn() -> bool) -> Option<Vec<u8>> {
        Self::dispatch(plan, input, workspace.storage()?, true, stop)
    }
}

impl Gpu {
    /// Create a fresh report for one granted preview. No project or pixel state is retained.
    pub fn comparison() -> craft_field::optics::Comparison {
        craft_field::optics::Comparison::scaled(optics::dispatch)
    }

    #[cfg(feature = "raster")]
    fn dispatch(plan: &ComputePlan, input: PixelInputs<'_>, cache: &mut Option<Buffers>, retain: bool, stop: &dyn Fn() -> bool) -> Option<Vec<u8>> {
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
        if gpu.busy.load(Ordering::Acquire) {
            gpu.device.poll(wgpu::PollType::Poll).ok()?;
            if gpu.busy.load(Ordering::Acquire) {
                return None;
            }
        }
        gpu.prepare(plan.wgsl())?;
        if stop() {
            return None;
        }
        let result = checked(&gpu.device, || gpu.run(plan, input, cache, retain, stop));
        if result.is_none() {
            *cache = None;
            *state = None;
        }
        result.flatten().filter(|_| !stop())
    }
}
