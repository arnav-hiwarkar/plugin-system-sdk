//! A native host backend for the kit's bounded pixel programs.
mod optics;
#[cfg(feature = "raster")]
use craft_field::ComputePlan;
#[cfg(feature = "raster")]
use craft_plugin_lab::portrait::{PixelAccelerator, PixelInputs, PixelWorkspace};
use pollster::block_on;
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

struct Program {
    shader: String,
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
}

struct Renderer {
    device: Device,
    queue: Queue,
    pipelines: std::collections::VecDeque<Program>,
    busy: Arc<AtomicBool>,
    lost: Arc<AtomicBool>,
    optical_scratch: Option<(wgpu::Buffer, Reservation)>,
    empty_pattern: std::sync::OnceLock<wgpu::Buffer>,
    diffusion_response: std::sync::OnceLock<wgpu::Buffer>,
    #[cfg(feature = "raster")]
    identity: Arc<()>,
}

const MAX_RETAINED: usize = 48 * 1024 * 1024;
static RETAINED: AtomicUsize = AtomicUsize::new(0);

struct Reservation(usize);

impl Reservation {
    fn claim(bytes: usize) -> Option<Self> {
        RETAINED
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |used| {
                used.checked_add(bytes).filter(|&next| next <= MAX_RETAINED)
            })
            .ok()?;
        Some(Self(bytes))
    }
}
impl Drop for Reservation {
    fn drop(&mut self) {
        RETAINED.fetch_sub(self.0, Ordering::Relaxed);
    }
}

#[cfg(feature = "raster")]
struct Buffers {
    device: Arc<()>,
    output: wgpu::Buffer,
    params: wgpu::Buffer,
    lut: Option<(Vec<u8>, wgpu::Buffer)>,
    reservation: Option<Reservation>,
}

// A held destination must be cleared in the same submission that copies
// the result. Only one-shot previews may map their destination directly.
#[cfg(feature = "raster")]
fn raster_output_usage(features: wgpu::Features, retain: bool) -> Usage {
    if !retain && features.contains(wgpu::Features::MAPPABLE_PRIMARY_BUFFERS) {
        Usage::STORAGE | Usage::MAP_READ
    } else {
        Usage::STORAGE | Usage::COPY_SRC | Usage::COPY_DST
    }
}

static RENDERER: Mutex<Option<Renderer>> = Mutex::new(None);

fn checked<T>(device: &Device, f: impl FnOnce() -> T) -> Option<T> {
    let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
    let invalid = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let value = f();
    let errors = [
        block_on(invalid.pop()),
        block_on(internal.pop()),
        block_on(memory.pop()),
    ];
    errors.into_iter().all(|e| e.is_none()).then_some(value)
}

impl Renderer {
    fn open() -> Option<Self> {
        if wgpu::Instance::enabled_backend_features().is_empty() {
            return None;
        }
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = block_on(instance.request_adapter(&Default::default())).ok()?;
        let required_features = if adapter.get_info().device_type == wgpu::DeviceType::IntegratedGpu
        {
            adapter.features() & wgpu::Features::MAPPABLE_PRIMARY_BUFFERS
        } else {
            wgpu::Features::empty()
        };
        let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_features,
            ..Default::default()
        }))
        .ok()?;
        let lost = Arc::new(AtomicBool::new(false));
        let signal = lost.clone();
        device.set_device_lost_callback(move |_, _| signal.store(true, Ordering::Release));
        Some(Self {
            lost,
            optical_scratch: None,
            device,
            queue,
            pipelines: Default::default(),
            busy: Arc::new(AtomicBool::new(false)),
            empty_pattern: Default::default(),
            diffusion_response: Default::default(),
            #[cfg(feature = "raster")]
            identity: Arc::new(()),
        })
    }

    fn acquire(state: &mut Option<Self>) -> Option<&mut Self> {
        if let Some(gpu) = state.as_ref() {
            let busy = gpu.busy.load(Ordering::Acquire);
            if (busy && gpu.device.poll(wgpu::PollType::Poll).is_err())
                || gpu.lost.load(Ordering::Acquire)
            {
                *state = None;
            } else if gpu.busy.load(Ordering::Acquire) {
                return None;
            }
        }
        if state.is_none() {
            *state = Self::open();
        }
        state.as_mut()
    }

    // Only integrated adapters opt into mapping primary resources in open().
    // MAP_WRITE avoids wgpu's mapped-at-creation staging allocation and blit.
    fn upload_usage(device: &Device, usage: Usage) -> Usage {
        if device
            .features()
            .contains(wgpu::Features::MAPPABLE_PRIMARY_BUFFERS)
        {
            usage | Usage::MAP_WRITE
        } else {
            usage
        }
    }

    fn prepare(&mut self, shader: &str) -> Option<()> {
        let device = &self.device;
        if let Some(i) = self
            .pipelines
            .iter()
            .position(|program| program.shader == shader)
        {
            if i == 0 {
                return Some(());
            }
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
            // An inferred layout belongs to this exact pipeline. Evict them together.
            let layout = checked(device, || pipeline.get_bind_group_layout(0))?;
            if self.pipelines.len() >= 4 {
                self.pipelines.pop_back();
            }
            self.pipelines.push_front(Program {
                shader: shader.to_owned(),
                pipeline,
                layout,
            });
        }
        Some(())
    }

    #[cfg(feature = "raster")]
    fn upload(
        &self,
        bytes: usize,
        stop: &dyn Fn() -> bool,
        pixel: impl Fn(usize) -> [u8; 4],
    ) -> Option<wgpu::Buffer> {
        let b = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: bytes as u64,
            usage: Self::upload_usage(&self.device, Usage::STORAGE),
            mapped_at_creation: true,
        });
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
                mapping
                    .slice(start * 4..(start + count) * 4)
                    .copy_from_slice(chunk.as_flattened());
            }
        }
        b.unmap();
        Some(b)
    }

    fn submit(&self, encoder: wgpu::CommandEncoder) -> wgpu::SubmissionIndex {
        let busy = self.busy.clone();
        encoder.on_submitted_work_done(move || busy.store(false, Ordering::Release));
        self.busy.store(true, Ordering::Release);
        self.queue.submit([encoder.finish()])
    }

    // Dropping an unsubmitted mapped upload can enqueue a staging copy.
    // Run this after the encoding locals are gone, under the renderer lock.
    fn retire_uploads<T>(&self, result: Option<T>) -> Option<T> {
        if result.is_none() && !self.busy.load(Ordering::Acquire) && !self.lost.load(Ordering::Acquire) {
            self.submit(self.device.create_command_encoder(&Default::default()));
        }
        result
    }

    fn submit_read<T>(
        &self,
        encoder: wgpu::CommandEncoder,
        readback: &wgpu::Buffer,
        bytes: usize,
        stop: &dyn Fn() -> bool,
        consume: impl FnOnce(&[u8]) -> Option<T>,
    ) -> Option<T> {
        let device = &self.device;
        let (tx, rx) = mpsc::sync_channel(1);
        encoder.map_buffer_on_submit(readback, wgpu::MapMode::Read, .., move |result| {
            let _ = tx.send(result);
        });
        let submission = self.submit(encoder);
        // The map request belongs to this submission only. Cancel it on
        // every early exit, even if a later poll completes the GPU work.
        // The busy flag still belongs to the completion callback.
        struct PendingRead<'a>(&'a wgpu::Buffer);
        impl Drop for PendingRead<'_> {
            fn drop(&mut self) {
                self.0.unmap();
            }
        }
        let _pending = PendingRead(readback);
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            if stop() || self.lost.load(Ordering::Acquire) {
                return None;
            }
            if Instant::now() >= deadline {
                self.lost.store(true, Ordering::Release);
                return None;
            }
            match device.poll(wgpu::PollType::Wait {
                submission_index: Some(submission.clone()),
                timeout: Some(Duration::from_millis(5)),
            }) {
                Ok(_) => break,
                Err(wgpu::PollError::Timeout) => continue,
                Err(_) => {
                    self.lost.store(true, Ordering::Release);
                    return None;
                }
            }
        }
        if !matches!(rx.try_recv(), Ok(Ok(()))) {
            self.lost.store(true, Ordering::Release);
            return None;
        }
        readback
            .get_mapped_range(..)
            .ok()
            .filter(|values| values.len() == bytes && !stop() && !self.lost.load(Ordering::Acquire))
            .and_then(|values| consume(&values))
    }
    #[cfg(feature = "raster")]
    fn run(
        &self,
        plan: &ComputePlan,
        input: PixelInputs<'_>,
        cache: &mut Option<Buffers>,
        retain: bool,
        stop: &dyn Fn() -> bool,
    ) -> Option<Vec<u8>> {
        let (device, queue) = (&self.device, &self.queue);
        let Program {
            pipeline, layout, ..
        } = self.pipelines.front()?;
        let bytes = plan.byte_len();
        let n = bytes as u64;
        let selected = |i: usize| input.selection[i] != 0 && input.source[i][3] != 0;
        let src = self.upload(bytes, stop, |i| {
            if selected(i) { input.source[i] } else { [0; 4] }
        })?;
        let donor = |other: &[[u8; 4]]| {
            if std::ptr::eq(input.source, other) {
                return Some(src.clone());
            }
            self.upload(bytes, stop, |i| {
                if selected(i) && other[i][3] != 0 {
                    other[i]
                } else {
                    [0; 4]
                }
            })
        };
        let layer = if let Some(other) = input.reference {
            Some(donor(other)?)
        } else {
            None
        };
        let layer2 = match input.second_reference {
            Some(other)
                if input
                    .reference
                    .is_some_and(|first| std::ptr::eq(first, other)) =>
            {
                layer.clone()
            }
            Some(other) => Some(donor(other)?),
            None => None,
        };
        let weights = self.upload(bytes, stop, |i| {
            [
                input.selection[i],
                input.brush.map_or(255, |brush| brush[i]),
                0,
                0,
            ]
        })?;
        let buffer = |size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let params_size = plan.uniforms().len() as u64;
        let output_usage = raster_output_usage(device.features(), retain);
        let direct = output_usage.contains(Usage::MAP_READ);
        let mut buffers = cache
            .take()
            .filter(|b| {
                Arc::ptr_eq(&b.device, &self.identity)
                    && b.output.size() == n
                    && b.output.usage() == output_usage
                    && b.params.size() == params_size
            })
            .unwrap_or_else(|| Buffers {
                device: self.identity.clone(),
                output: buffer(n, output_usage),
                params: buffer(params_size, Usage::UNIFORM | Usage::COPY_DST),
                lut: None,
                reservation: None,
            });
        if retain && buffers.reservation.is_none() {
            buffers.reservation =
                Reservation::claim(bytes + plan.uniforms().len() + 2 * 17 * 17 * 17 * 16);
        }
        let dst = &buffers.output;
        let params = &buffers.params;

        let mut update_lut = false;
        let lattice = if let Some(values) = plan.lattice() {
            if buffers
                .lut
                .as_ref()
                .is_none_or(|(v, _)| v.as_slice() != values)
            {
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
            wgpu::BindGroupEntry {
                binding: 4,
                resource: weights.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 0,
                resource: src.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: dst.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: params.as_entire_binding(),
            },
        ];
        if let Some(b) = &layer {
            entries.push(wgpu::BindGroupEntry {
                binding: 3,
                resource: b.as_entire_binding(),
            });
        }
        if let Some(b) = &layer2 {
            entries.push(wgpu::BindGroupEntry {
                binding: 5,
                resource: b.as_entire_binding(),
            });
        }
        if let Some(b) = lattice {
            entries.push(wgpu::BindGroupEntry {
                binding: 6,
                resource: b.as_entire_binding(),
            });
        }
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout,
            entries: &entries,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: None,
                timestamp_writes: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            let [x, y] = plan.workgroups();
            pass.dispatch_workgroups(x, y, 1);
        }
        let staging;
        let readback = if direct {
            dst
        } else {
            staging = buffer(n, Usage::MAP_READ | Usage::COPY_DST);
            encoder.copy_buffer_to_buffer(dst, 0, &staging, 0, n);
            &staging
        };
        if buffers.reservation.is_some() {
            encoder.clear_buffer(dst, 0, None);
        }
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
        if buffers.reservation.is_some() && !stop() {
            *cache = Some(buffers);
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
        if passes
            .iter()
            .any(|pass| matches!(pass, craft_field::optics::Pass::Aperture { .. }))
        {
            return None;
        }
        optics::dispatch(passes, luma, width, 1.0, linear, stop)
    }

    fn preview(
        &self,
        plan: &ComputePlan,
        input: PixelInputs<'_>,
        stop: &dyn Fn() -> bool,
    ) -> Option<Vec<u8>> {
        Self::dispatch(plan, input, &mut None, false, stop)
    }

    fn preview_held(
        &self,
        plan: &ComputePlan,
        input: PixelInputs<'_>,
        workspace: &mut PixelWorkspace,
        stop: &dyn Fn() -> bool,
    ) -> Option<Vec<u8>> {
        Self::dispatch(plan, input, workspace.storage()?, true, stop)
    }
}

impl Gpu {
    /// Create a fresh report for one granted preview. No project or pixel state is retained.
    pub fn comparison() -> craft_field::optics::Comparison {
        craft_field::optics::Comparison::scaled(optics::dispatch)
    }

    #[cfg(feature = "raster")]
    fn dispatch(
        plan: &ComputePlan,
        input: PixelInputs<'_>,
        cache: &mut Option<Buffers>,
        retain: bool,
        stop: &dyn Fn() -> bool,
    ) -> Option<Vec<u8>> {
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
        let gpu = Renderer::acquire(&mut state)?;
        if stop() {
            return None;
        }
        gpu.prepare(plan.wgsl())?;
        if stop() {
            return None;
        }
        let result = checked(&gpu.device, || {
            gpu.retire_uploads(gpu.run(plan, input, cache, retain, stop))
        });
        if result.is_none() || gpu.lost.load(Ordering::Acquire) {
            *cache = None;
            *state = None;
            return None;
        }
        result.flatten().filter(|_| !stop())
    }
}

#[cfg(all(test, feature = "raster"))]
#[test]
fn direct_readback_never_aliases_a_retained_or_unmappable_output() {
    let shared = wgpu::Features::MAPPABLE_PRIMARY_BUFFERS;
    assert!(raster_output_usage(shared, false).contains(Usage::MAP_READ));
    for (features, held) in [
        (shared, true),
        (wgpu::Features::empty(), false),
        (wgpu::Features::empty(), true),
    ] {
        let usage = raster_output_usage(features, held);
        assert!(!usage.contains(Usage::MAP_READ));
        assert!(usage.contains(Usage::COPY_SRC | Usage::COPY_DST));
    }
}
