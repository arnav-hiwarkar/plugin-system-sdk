use crate::{Kernel, Pixel, Refusal, Window};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Sampling {
    Point,
    Stencil {
        radius: u8,
    },
    /// One directional pass with overlap only along the active axis.
    Horizontal {
        radius: u8,
    },
    Vertical {
        radius: u8,
    },
    /// Run horizontal then vertical kernels over separate immutable inputs.
    Separable {
        radius: u8,
    },
}

#[derive(Clone, Copy)]
pub(super) enum Pass {
    Point,
    Stencil,
    Horizontal,
    Vertical,
}

impl Pass {
    pub(super) fn entry(self) -> &'static str {
        match self {
            Self::Point => "craft_tile_run_v2",
            Self::Stencil => "craft_tile_stencil_v2",
            Self::Horizontal => "craft_tile_horizontal_v2",
            Self::Vertical => "craft_tile_vertical_v2",
        }
    }
}

struct Chunk {
    window: Window,
    first: [usize; 2],
    extent: [usize; 2],
}

/// Both axes share the same sample and instance limits, including overlap.
pub struct FramePlan {
    size: [usize; 2],
    passes: Vec<(Pass, Vec<Chunk>)>,
    samples: usize,
    tiles: usize,
}

impl FramePlan {
    pub const MAX_SIDE: u32 = 256;
    pub const MAX_SAMPLES: usize = 81920;
    pub const MAX_TILES: usize = 36;

    pub fn new(size: [u32; 2], phase: f32, controls: [f32; 4], sampling: Sampling) -> Result<Self, Refusal> {
        if !size.iter().all(|v| (1..=Self::MAX_SIDE).contains(v)) {
            return Err(Refusal::Layout);
        }
        let mut plan = Self { size: size.map(|v| v as usize), passes: Vec::new(), samples: 0, tiles: 0 };
        let mut add = |pass, margin: [usize; 2]| {
            let stride = margin.map(|m| 64 - 2 * m);
            let [w, h] = plan.size;
            let mut chunks = Vec::new();
            for y in (0..h).step_by(stride[1]) {
                for x in (0..w).step_by(stride[0]) {
                    let first = [x, y];
                    let origin: [usize; 2] = std::array::from_fn(|k| first[k].saturating_sub(margin[k]));
                    let extent: [usize; 2] = std::array::from_fn(|k| stride[k].min(plan.size[k] - first[k]));
                    let span: [usize; 2] = std::array::from_fn(|k| (first[k] + extent[k] + margin[k]).min(plan.size[k]) - origin[k]);
                    plan.samples += span[0] * span[1];
                    plan.tiles += 1;
                    let window = Window { origin: origin.map(|n| n as u32), extent: span.map(|n| n as u32), frame: size, phase, controls };
                    if !window.valid() || plan.tiles > Self::MAX_TILES || plan.samples > Self::MAX_SAMPLES {
                        return Err(Refusal::Layout);
                    }
                    chunks.push(Chunk { window, first, extent });
                }
            }
            plan.passes.push((pass, chunks));
            Ok(())
        };
        match sampling {
            Sampling::Point => add(Pass::Point, [0; 2])?,
            Sampling::Stencil { radius: r @ 1..=8 } => add(Pass::Stencil, [usize::from(r); 2])?,
            Sampling::Horizontal { radius: r @ 1..=8 } => add(Pass::Horizontal, [usize::from(r), 0])?,
            Sampling::Vertical { radius: r @ 1..=8 } => add(Pass::Vertical, [0, usize::from(r)])?,
            Sampling::Separable { radius: r @ 1..=8 } => {
                add(Pass::Horizontal, [usize::from(r), 0])?;
                add(Pass::Vertical, [0, usize::from(r)])?;
            }
            _ => return Err(Refusal::Layout),
        }
        Ok(plan)
    }

    /// Compose two single passes on the same frame under one shared work budget.
    pub fn then(mut self, next: Self) -> Result<Self, Refusal> {
        if self.size != next.size
            || self.passes.len() != 1
            || next.passes.len() != 1
            || self.samples + next.samples > Self::MAX_SAMPLES
            || self.tiles + next.tiles > Self::MAX_TILES
        {
            return Err(Refusal::Layout);
        }
        self.samples += next.samples;
        self.tiles += next.tiles;
        self.passes.extend(next.passes);
        Ok(self)
    }

    pub fn fuel_limit(&self) -> u64 {
        self.samples as u64 * 1000 + self.tiles as u64 * 50_000
    }

    /// Use only inside the development worker. A failed tile or revoked request discards all output.
    pub fn render<'a>(&self, kernel: &Kernel, current: impl Fn() -> bool, source: impl FnOnce() -> &'a [Pixel]) -> Result<Vec<Pixel>, Refusal> {
        let [w, h] = self.size;
        if !current() {
            return Err(Refusal::Stale);
        }
        if self.passes.iter().any(|(pass, _)| !matches!(kernel.0.get_export(pass.entry()), Some(wasmtime::ExternType::Func(_)))) {
            return Err(Refusal::Layout);
        }
        let source = source();
        if source.len() != w * h {
            return Err(Refusal::Layout);
        }
        let mut previous: Option<Vec<Pixel>> = None;
        for &(pass, ref chunks) in &self.passes {
            let input = previous.as_deref().unwrap_or(source);
            let mut result = vec![[0.0; 4]; input.len()];
            let mut tile = Vec::with_capacity(4096);
            for chunk in chunks {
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
                let out = kernel.invoke(tw, th, Some((chunk.window, pass)), &current, || &tile)?;
                for row in y..y + ch {
                    let src = (row - top) * tw + x - left;
                    let dst = row * w + x;
                    result[dst..dst + cw].copy_from_slice(&out[src..src + cw]);
                }
            }
            previous = Some(result);
        }
        if !current() {
            return Err(Refusal::Stale);
        }
        previous.ok_or(Refusal::Layout)
    }
}
