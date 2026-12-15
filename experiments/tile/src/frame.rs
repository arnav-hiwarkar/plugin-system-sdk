use crate::{Kernel, Pixel, Refusal, Window};

/// Which of the two window entry points a trusted development fixture implements.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Sampling {
    Point,
    Stencil { radius: u8 },
}

impl Sampling {
    pub(super) fn entry(self) -> &'static str {
        match self {
            Self::Point => "craft_tile_run_v2",
            Self::Stencil { .. } => "craft_tile_stencil_v2",
        }
    }
}

struct Chunk {
    window: Window,
    first: [usize; 2],
    extent: [usize; 2],
}

/// A complete work estimate made before source access. Interior tile borders overlap for neighborhood reads.
pub struct FramePlan {
    size: [usize; 2],
    sampling: Sampling,
    chunks: Vec<Chunk>,
    samples: usize,
}

impl FramePlan {
    pub const MAX_SIDE: u32 = 256;
    pub const MAX_SAMPLES: usize = 81920;
    pub const MAX_TILES: usize = 36;

    pub fn new(size: [u32; 2], phase: f32, controls: [f32; 4], sampling: Sampling) -> Result<Self, Refusal> {
        if !size.iter().all(|v| (1..=Self::MAX_SIDE).contains(v)) {
            return Err(Refusal::Layout);
        }
        let margin = match sampling {
            Sampling::Point => 0usize,
            Sampling::Stencil { radius: radius @ 1..=8 } => usize::from(radius),
            _ => return Err(Refusal::Layout),
        };
        let stride = 64 - 2 * margin;
        let [w, h] = size.map(|v| v as usize);
        let mut chunks = Vec::with_capacity(w.div_ceil(stride) * h.div_ceil(stride));
        let mut samples = 0;
        for y in (0..h).step_by(stride) {
            for x in (0..w).step_by(stride) {
                let first = [x, y];
                let origin = first.map(|i| i.saturating_sub(margin));
                let extent: [usize; 2] = std::array::from_fn(|k| stride.min(size[k] as usize - first[k]));
                let span: [usize; 2] = std::array::from_fn(|k| (first[k] + extent[k] + margin).min(size[k] as usize) - origin[k]);
                samples += span[0] * span[1];
                let window = Window { origin: origin.map(|n| n as u32), extent: span.map(|n| n as u32), frame: size, phase, controls };
                if !window.valid() || chunks.len() >= Self::MAX_TILES || samples > Self::MAX_SAMPLES {
                    return Err(Refusal::Layout);
                }
                chunks.push(Chunk { window, first, extent });
            }
        }
        Ok(Self { size: [w, h], sampling, chunks, samples })
    }

    pub fn fuel_limit(&self) -> u64 {
        self.samples as u64 * 1000 + self.chunks.len() as u64 * 50_000
    }

    /// Use only inside the development worker. A failed tile or revoked request discards all output.
    pub fn render<'a>(&self, kernel: &Kernel, current: impl Fn() -> bool, source: impl FnOnce() -> &'a [Pixel]) -> Result<Vec<Pixel>, Refusal> {
        let [w, h] = self.size;
        if !current() {
            return Err(Refusal::Stale);
        }
        let input = source();
        if input.len() != w * h {
            return Err(Refusal::Layout);
        }
        let mut result = vec![[0.0; 4]; input.len()];
        let mut tile = Vec::with_capacity(4096);
        for chunk in &self.chunks {
            if !current() {
                return Err(Refusal::Stale);
            }
            let [x, y] = chunk.first;
            let [cw, ch] = chunk.extent;
            let [left, top] = chunk.window.origin.map(|n| n as usize);
            let [tw, th] = chunk.window.extent.map(|n| n as usize);
            tile.clear();
            for row in top..top + th {
                let start = row * w + left;
                tile.extend_from_slice(&input[start..start + tw]);
            }
            let out = kernel.invoke(tw, th, Some((chunk.window, self.sampling)), &current, || &tile)?;
            for row in y..y + ch {
                let src = (row - top) * tw + x - left;
                let dst = row * w + x;
                result[dst..dst + cw].copy_from_slice(&out[src..src + cw]);
            }
        }
        if !current() {
            return Err(Refusal::Stale);
        }
        Ok(result)
    }
}
