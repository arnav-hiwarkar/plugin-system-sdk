//! Transfer a finished limited-range NV12 or P010 frame into the encoder's own IOSurface.
use super::*;
use objc2_core_video::{CVMetalTexture, CVMetalTextureCache, CVMetalTextureGetTexture, CVPixelBufferGetPixelFormatType};
use objc2_metal::{MTLPixelFormat, MTLTextureType};
use wgpu::hal::api::Metal;

/// A session's pool. Cloning this handle does not retain a rendered frame.
#[derive(Clone)]
pub struct SurfacePool {
    pool: CFRetained<CVPixelBufferPool>,
    size: [u32; 2],
    hdr: Option<hdr::Transfer>,
}

// SAFETY: Core Video pools support concurrent allocation. Each allocation is privately owned.
unsafe impl Send for SurfacePool {}
// SAFETY: shared access only allocates new frames through the thread-safe pool.
unsafe impl Sync for SurfacePool {}

/// Completed, immutable bi-planar picture. Its storage stays live through encoder submission.
pub struct Surface {
    buffer: CFRetained<CVImageBuffer>,
    pool: SurfacePool,
}

// SAFETY: only returned after GPU completion. Ownership prevents simultaneous writes.
unsafe impl Send for Surface {}
// SAFETY: sharing a completed picture only permits read-only encoder input.
unsafe impl Sync for Surface {}

struct Lease {
    _view: CFRetained<CVMetalTexture>,
    _buffer: CFRetained<CVImageBuffer>,
}
// SAFETY: owned, immutable Core Video references, released by the graphics device at retirement.
unsafe impl Send for Lease {}
// SAFETY: no access through shared references. The lease only defers destruction.
unsafe impl Sync for Lease {}

impl VtEncoder {
    /// Only planar SDR sessions can receive NV12 directly.
    pub fn surface_pool(&self) -> Option<SurfacePool> {
        if self.input != VtInput::Nv12 {
            return None;
        }
        Some(SurfacePool { pool: self.pool.clone()?, size: [self.config.width, self.config.height], hdr: None })
    }

    /// Only Main 10 sessions accept high-aligned P010 with the session's PQ or HLG transfer.
    pub fn p010_surface_pool(&self) -> Option<SurfacePool> {
        Some(SurfacePool { pool: self.pool.clone()?, size: [self.config.width, self.config.height], hdr: Some(self.hdr?) })
    }

    /// Submit a completed frame from this session without mapping its planes.
    pub fn encode_surface(&mut self, index: u64, surface: &Surface) -> Result<Vec<VtPacket>, String> {
        if self.input != surface.pool.input() || !self.pool.as_deref().is_some_and(|pool| std::ptr::eq(pool, &*surface.pool.pool)) {
            return Err("The picture belongs to another encoder session.".into());
        }
        self.encode_picture(index, &surface.buffer)
    }
}

impl SurfacePool {
    /// The layout and sample depth required by the owning session.
    pub fn input(&self) -> VtInput {
        if self.hdr.is_some() { VtInput::P010 } else { VtInput::Nv12 }
    }

    /// Source holds full-width luma rows followed by half as many interleaved UV rows.
    /// P010 samples have the ten meaningful bits in bits 6 through 15 of each little-endian word.
    /// The buffer and queue must belong to the same Metal device. Row starts align to 256 bytes.
    pub fn transfer(&self, device: &wgpu::Device, queue: &wgpu::Queue, src: &wgpu::Buffer, size: [u32; 2]) -> Option<Surface> {
        let [w, h] = size;
        if size != self.size || !w.is_multiple_of(2) || !h.is_multiple_of(2) || !src.usage().contains(wgpu::BufferUsages::COPY_SRC) {
            return None;
        }
        let (bytes, formats) = if self.hdr.is_some() {
            if !device.features().contains(wgpu::Features::TEXTURE_FORMAT_16BIT_NORM) {
                return None;
            }
            (2, [(wgpu::TextureFormat::R16Unorm, MTLPixelFormat::R16Unorm), (wgpu::TextureFormat::Rg16Unorm, MTLPixelFormat::RG16Unorm)])
        } else {
            (1, [(wgpu::TextureFormat::R8Unorm, MTLPixelFormat::R8Unorm), (wgpu::TextureFormat::Rg8Unorm, MTLPixelFormat::RG8Unorm)])
        };
        let pitch = w.checked_mul(bytes)?.checked_next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)?;
        let uv = u64::from(pitch) * u64::from(h);
        if src.size() < uv + uv / 2 {
            return None;
        }
        let mut raw = std::ptr::null_mut();
        // SAFETY: the pool is retained, the out pointer lives through this call.
        if unsafe { CVPixelBufferPool::create_pixel_buffer(None, &self.pool, NonNull::from(&mut raw)) } != 0 {
            return None;
        }
        // SAFETY: the create rule transfers one retain to this scope.
        let buffer = unsafe { CFRetained::from_raw(NonNull::new(raw)?) };
        if CVPixelBufferGetPixelFormatType(&buffer) != self.input().pixel_format() {
            return None;
        }
        let mut cache = std::ptr::null_mut();
        {
            // SAFETY: borrow the native device solely to create its Core Video texture cache.
            let hal = unsafe { device.as_hal::<Metal>() }?;
            // SAFETY: live Metal device, defaults for optional settings, valid out pointer.
            if unsafe { CVMetalTextureCache::create(None, None, hal.raw_device(), None, NonNull::from(&mut cache)) } != 0 {
                return None;
            }
        }
        // SAFETY: the created cache is retained and non-null.
        let cache = unsafe { CFRetained::from_raw(NonNull::new(cache)?) };
        let mut encoder = device.create_command_encoder(&Default::default());
        for (plane, (format, native)) in formats.into_iter().enumerate() {
            let offset = if plane == 0 { 0 } else { uv };
            let dim = wgpu::Extent3d { width: w >> plane, height: h >> plane, depth_or_array_layers: 1 };
            if CVPixelBufferGetWidthOfPlane(&buffer, plane) != dim.width as usize
                || CVPixelBufferGetHeightOfPlane(&buffer, plane) != dim.height as usize
            {
                return None;
            }
            let mut view = std::ptr::null_mut();
            // SAFETY: this is a checked bi-planar buffer with these plane dimensions and formats.
            if unsafe {
                CVMetalTextureCache::create_texture_from_image(
                    None,
                    &cache,
                    &buffer,
                    None,
                    native,
                    dim.width as usize,
                    dim.height as usize,
                    plane,
                    NonNull::from(&mut view),
                )
            } != 0
            {
                return None;
            }
            // SAFETY: on success the cache returns a retained wrapper.
            let view = unsafe { CFRetained::from_raw(NonNull::new(view)?) };
            let texture = CVMetalTextureGetTexture(&view)?;
            let lease = Lease { _view: view, _buffer: buffer.clone() };
            // SAFETY: each 2D plane belongs to this device, has one mip and one layer, and the
            // Core Video wrapper and its storage live until wgpu drops the imported resource.
            let raw = unsafe {
                wgpu::hal::metal::Device::texture_from_raw(
                    texture,
                    format,
                    MTLTextureType::Type2D,
                    1,
                    1,
                    dim.into(),
                    Some(Box::new(move || drop(lease))),
                )
            };
            let desc = wgpu::TextureDescriptor {
                label: Some("Encoder plane"),
                size: dim,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            };
            // SAFETY: matching descriptor, no other GPU or CPU access until the full overwrite completes.
            let dst = unsafe { device.create_texture_from_hal::<Metal>(raw, &desc, wgpu::TextureUses::UNINITIALIZED) };
            encoder.copy_buffer_to_texture(
                wgpu::TexelCopyBufferInfo {
                    buffer: src,
                    layout: wgpu::TexelCopyBufferLayout { offset, bytes_per_row: Some(pitch), rows_per_image: None },
                },
                dst.as_image_copy(),
                dim,
            );
        }
        let submission = queue.submit([encoder.finish()]);
        device.poll(wgpu::PollType::Wait { submission_index: Some(submission), timeout: Some(std::time::Duration::from_secs(10)) }).ok()?;
        if let Some(transfer) = self.hdr {
            transfer.tag_buffer(&buffer);
        }
        Some(Surface { buffer, pool: self.clone() })
    }
}
