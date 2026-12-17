//! Ordered linear-light passes. Only typed numbers survive review and native persistence.
use serde::{Deserialize, Serialize};
mod aperture;
mod diffusion;
mod glass;
mod regions;
mod resident;
pub use diffusion::{diffusion_decay, diffusion_response};
pub use regions::{FullFrameReason, Region, RegionPlan};
pub use resident::{BLOOM_WGSL, BloomPass};

type Pixel = [f32; 4];
type Native = fn(&[Pass], [f32; 3], usize, &[Pixel], &dyn Fn() -> bool) -> Option<Vec<Pixel>>;
type Scaled = fn(&[Pass], [f32; 3], usize, f32, &[Pixel], &dyn Fn() -> bool) -> Option<Vec<Pixel>>;

#[derive(Clone, Copy)]
enum Dispatch {
    Native(Native),
    Scaled(Scaled),
}

enum Verification<'a> {
    Draft,
    Direct,
    Compare(&'a Comparison),
}

/// One private video preview. A trusted adapter dispatches the admitted passes on its
/// own device. Only counters survive the render, including across motion-blur samples.
pub struct Comparison {
    dispatch: Dispatch,
    stats: std::sync::Mutex<Metrics>,
}

#[derive(Default)]
struct Metrics {
    matched: usize,
    fallback: usize,
    different: usize,
    peak: f32,
}

impl Comparison {
    pub fn new(dispatch: Native) -> Self {
        Self { dispatch: Dispatch::Native(dispatch), stats: std::sync::Mutex::default() }
    }

    /// The host receives scaled radii and split distances. CRT pitch stays in source pixels.
    pub fn scaled(dispatch: Scaled) -> Self {
        Self { dispatch: Dispatch::Scaled(dispatch), stats: std::sync::Mutex::default() }
    }
    pub fn report(&self) -> String {
        let stats = self.stats.lock().unwrap_or_else(|e| e.into_inner());
        if stats.different != 0 {
            format!("CPU fallback · {} pixel differences · peak linear error {:.3e} before Strength", stats.different, stats.peak)
        } else if stats.fallback != 0 {
            format!("CPU fallback on {} frame samples · unsupported scale, size, work or device", stats.fallback)
        } else if stats.matched == 0 {
            "No optical samples evaluated".into()
        } else {
            format!("GPU · {} frame samples matched CPU exactly before Strength", stats.matched)
        }
    }

    fn compare(&self, candidate: Option<&[Pixel]>, canonical: &[Pixel], stop: &impl Fn() -> bool) -> Result<bool, &'static str> {
        let Some(image) = candidate else {
            let mut stats = self.stats.lock().unwrap_or_else(|e| e.into_inner());
            stats.fallback = stats.fallback.saturating_add(1);
            return Ok(false);
        };
        let mut different = 0;
        let mut peak = 0.0f32;
        for (row, reference) in image.chunks(1024).zip(canonical.chunks(1024)) {
            check(stop)?;
            for (a, b) in row.iter().zip(reference) {
                if a.map(f32::to_bits) != b.map(f32::to_bits) {
                    different += 1;
                    for c in 0..4 {
                        peak = peak.max((a[c] - b[c]).abs());
                    }
                }
            }
        }
        let mut stats = self.stats.lock().unwrap_or_else(|e| e.into_inner());
        stats.different = stats.different.saturating_add(different);
        stats.peak = stats.peak.max(peak);
        stats.matched = stats.matched.saturating_add(usize::from(different == 0));
        Ok(different == 0)
    }
}

const LIMIT: usize = 4096 * 2304;
const SIDE: usize = 16384;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Pass {
    /// Outward barrel displacement with increasing RGB separation and edge shading.
    Lens {
        bend: f32,
        fringe: f32,
        shade: f32,
    },
    /// Static, alpha-weighted linear grain. No external randomness or clock.
    Grain {
        amount: f32,
        chroma: f32,
        cell: u8,
        seed: u32,
    },
    /// Circular (zero blades) or polygonal highlight footprint. Positive degrees turn clockwise.
    Aperture {
        radius: u8,
        threshold: f32,
        knee: f32,
        gain: f32,
        tint: [f32; 3],
        blades: u8,
        angle: f32,
        aspect: f32,
    },
    /// Two-sided exponential tails along each axis. Perceptual mode applies
    /// an sRGB-shaped response in the current primaries, then returns to linear.
    Diffusion {
        radius: u8,
        threshold: f32,
        knee: f32,
        gain: f32,
        tint: [f32; 3],
        perceptual: bool,
    },
    Bloom {
        radius: u8,
        threshold: f32,
        knee: f32,
        gain: f32,
        tint: [f32; 3],
    },
    /// Gate the full highlight color, then distribute it with a separable tent.
    SoftGlow {
        radius: u8,
        threshold: f32,
        knee: f32,
        gain: f32,
        tint: [f32; 3],
    },
    /// Colorize a Sobel contour without moving alpha.
    Contour {
        threshold: f32,
        softness: f32,
        gain: f32,
        colors: [[f32; 3]; 3],
        vertical: bool,
        alpha_edges: bool,
        background: f32,
    },
    Outline {
        threshold: f32,
        softness: f32,
        gain: f32,
        tint: [f32; 3],
    },
    Kernel {
        weights: [f32; 9],
        amount: f32,
        gain: f32,
        bias: f32,
    },
    /// A sinusoidal line screen fitted to the current image height. Phase is in cycles.
    Raster {
        lines: u16,
        depth: f32,
        phase: f32,
        gain: f32,
    },
    Crt {
        pitch: u8,
        scan: f32,
        grille: f32,
        split: u8,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Optics {
    pub version: u8,
    pub passes: Vec<Pass>,
}

/// Native animation values for one bound glow pass, at full resolution.
/// Changes retain the reviewed kernel, light response and stack order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glow {
    pub radius: u8,
    pub threshold: f32,
    pub knee: f32,
    pub gain: f32,
    pub tint: [f32; 3],
}

impl Pass {
    /// Only spatial light-spreading passes expose these controls.
    pub fn glow(&self) -> Option<Glow> {
        match *self {
            Self::Aperture { radius, threshold, knee, gain, tint, .. }
            | Self::Bloom { radius, threshold, knee, gain, tint }
            | Self::SoftGlow { radius, threshold, knee, gain, tint }
            | Self::Diffusion { radius, threshold, knee, gain, tint, .. } => Some(Glow { radius, threshold, knee, gain, tint }),
            _ => None,
        }
    }
}

/// Linear working primaries supplied by the editor. The host owns transfer functions.
#[derive(Clone, Copy, Debug)]
pub enum Primaries {
    Rec709,
    DisplayP3,
    Rec2020,
    AcesCg,
}

impl Primaries {
    fn coefficients(self) -> [f32; 3] {
        match self {
            Self::Rec709 => [0.2126, 0.7152, 0.0722],
            Self::DisplayP3 => [0.2289746, 0.6917385, 0.0792869],
            Self::Rec2020 => [0.2627, 0.6780, 0.0593],
            Self::AcesCg => [0.2722287, 0.6740818, 0.0536895],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stack {
    plan: Optics,
    contrast: f32,
    saturation: f32,
    strength: f32,
}

impl Optics {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !(1..=7).contains(&self.version) || !(1..=4).contains(&self.passes.len()) {
            return Err("Use optics v1–v7 with one to four passes.");
        }
        for &p in &self.passes {
            let valid = match p {
                Pass::Lens { bend, fringe, shade } => self.version >= 5 && unit(bend) && unit(fringe) && unit(shade),
                Pass::Grain { amount, chroma, cell, .. } => {
                    self.version >= 5 && (0.0..=0.5).contains(&amount) && unit(chroma) && (1..=32).contains(&cell)
                }
                Pass::Aperture { blades, angle, aspect, .. }
                    if self.version < 7
                        || !matches!(blades, 0 | 3..=12)
                        || !(-180.0..=180.0).contains(&angle)
                        || !(0.125..=1.0).contains(&aspect) =>
                {
                    false
                }
                Pass::Diffusion { .. } if self.version < 4 => false,
                Pass::SoftGlow { .. } if self.version < 3 => false,
                Pass::Aperture { radius, threshold, knee, gain, tint, .. }
                | Pass::Diffusion { radius, threshold, knee, gain, tint, .. }
                | Pass::SoftGlow { radius, threshold, knee, gain, tint }
                | Pass::Bloom { radius, threshold, knee, gain, tint } => {
                    (1..=96).contains(&radius)
                        && (0.0..=16.0).contains(&threshold)
                        && (0.0..=4.0).contains(&knee)
                        && (0.0..=8.0).contains(&gain)
                        && tint.into_iter().all(unit)
                }
                Pass::Contour { threshold, softness, gain, colors, background, .. } => {
                    self.version >= 6
                        && (0.0..=16.0).contains(&threshold)
                        && (0.001..=4.0).contains(&softness)
                        && (0.0..=8.0).contains(&gain)
                        && unit(background)
                        && colors.into_iter().flatten().all(unit)
                }
                Pass::Outline { threshold, softness, gain, tint } => {
                    (0.0..=16.0).contains(&threshold)
                        && (0.001..=4.0).contains(&softness)
                        && (0.0..=8.0).contains(&gain)
                        && tint.into_iter().all(unit)
                }
                Pass::Kernel { weights, amount, gain, bias } => {
                    self.version >= 2
                        && unit(amount)
                        && (0.0..=2.0).contains(&gain)
                        && (-2.0..=2.0).contains(&bias)
                        && weights.iter().map(|w| w.abs()).sum::<f32>() <= 16.0
                }
                Pass::Raster { lines, depth, phase, gain } => {
                    self.version >= 3 && (1..=2160).contains(&lines) && unit(depth) && unit(phase) && (0.0..=2.0).contains(&gain)
                }
                Pass::Crt { pitch, scan, grille, split } => (2..=64).contains(&pitch) && unit(scan) && unit(grille) && split <= 32,
            };
            if !valid {
                return Err("Check the stack version and optical control ranges, including radius, light, threshold, tint, lens and grain.");
            }
        }
        Ok(())
    }

    /// Evaluate the field once per pass. Source runs from zero to one in stack order.
    /// RGB controls light gain, threshold and radius or softness. CRT uses scan, grille and split.
    pub fn bind(&self, field: Option<&crate::Field>, contrast: f32, saturation: f32, strength: f32) -> Result<Stack, &'static str> {
        self.validate()?;
        let mut plan = self.clone();
        if let Some(f) = field {
            let n = plan.passes.len();
            let mut controls = std::array::from_fn::<_, 4, _>(|i| [i as f32 / n.saturating_sub(1).max(1) as f32; 3]);
            f.prepare(n, 1)?.row(0, &mut controls[..n])?;
            for (p, [a, b, c]) in plan.passes.iter_mut().zip(controls) {
                match p {
                    Pass::Lens { bend, fringe, shade } => {
                        *bend *= a;
                        *fringe *= b;
                        *shade *= c;
                    }
                    Pass::Grain { amount, chroma, cell, .. } => {
                        *amount *= a;
                        *chroma *= b;
                        *cell = ((*cell as f32 * c).round() as u8).max(1);
                    }
                    Pass::Raster { depth, phase, gain, .. } => {
                        *depth *= a;
                        *phase *= b;
                        *gain *= c;
                    }
                    Pass::Kernel { amount, gain, bias, .. } => {
                        *amount *= a;
                        *gain *= b;
                        *bias *= c;
                    }
                    Pass::Aperture { radius, threshold, gain, .. }
                    | Pass::Diffusion { radius, threshold, gain, .. }
                    | Pass::SoftGlow { radius, threshold, gain, .. }
                    | Pass::Bloom { radius, threshold, gain, .. } => {
                        *radius = ((*radius as f32 * c).round() as u8).max(1);
                        *threshold *= b;
                        *gain *= a;
                    }
                    Pass::Outline { threshold, softness, gain, .. } | Pass::Contour { threshold, softness, gain, .. } => {
                        *softness = (*softness * c).max(0.001);
                        *threshold *= b;
                        *gain *= a;
                    }
                    Pass::Crt { scan, grille, split, .. } => {
                        *scan *= a;
                        *grille *= b;
                        *split = (*split as f32 * c).round() as u8;
                    }
                }
            }
        }
        let stack = Stack { plan, contrast, saturation, strength };
        stack.validate()?;
        Ok(stack)
    }
}

fn scaled_distance(n: u8, scale: f32, lo: usize, hi: usize) -> usize {
    ((n as f32 * scale).round() as usize).clamp(lo, hi)
}

fn unit(v: f32) -> bool {
    (0.0..=1.0).contains(&v)
}
fn luma(p: Pixel, k: [f32; 3]) -> f32 {
    p[0] * k[0] + p[1] * k[1] + p[2] * k[2]
}
fn allocate<T: Copy>(n: usize, v: T) -> Result<Vec<T>, &'static str> {
    let mut out = Vec::new();
    out.try_reserve_exact(n).map_err(|_| "Insufficient optical workspace.")?;
    out.resize(n, v);
    Ok(out)
}
fn check(stop: &impl Fn() -> bool) -> Result<(), &'static str> {
    if stop() { Err("Optics cancelled.") } else { Ok(()) }
}

const PIXEL_RANGE: &str = "Optics requires finite half-float range RGB and unit alpha.";

enum Plane {
    Decoded(Vec<Pixel>),
    #[cfg(feature = "parallel-optics")]
    Prepared(Vec<Pixel>),
}

impl Stack {
    /// Effective controls at scale 1, after evaluating the complete field.
    pub fn passes(&self) -> &[Pass] {
        &self.plan.passes
    }

    /// Set one existing glow by its zero-based position in the full stack.
    /// Invalid values leave all passes unchanged, including on a failed edit.
    pub fn set_glow(&mut self, index: usize, glow: Glow) -> Result<(), &'static str> {
        let Some(slot) = self.plan.passes.get_mut(index) else {
            return Err("Choose a pass in the current optical stack.");
        };
        let Glow { radius, threshold, knee, gain, tint } = glow;
        let next = match *slot {
            Pass::Aperture { blades, angle, aspect, .. } => Pass::Aperture { radius, threshold, knee, gain, tint, blades, angle, aspect },
            Pass::Bloom { .. } => Pass::Bloom { radius, threshold, knee, gain, tint },
            Pass::SoftGlow { .. } => Pass::SoftGlow { radius, threshold, knee, gain, tint },
            Pass::Diffusion { perceptual, .. } => Pass::Diffusion { radius, threshold, knee, gain, tint, perceptual },
            _ => return Err("Only a reviewed glow pass has light controls."),
        };
        let previous = std::mem::replace(slot, next);
        if let Err(error) = self.validate() {
            self.plan.passes[index] = previous;
            return Err(error);
        }
        Ok(())
    }

    /// Isolate a private preview of the first n already bound passes. Keep
    /// global contrast, saturation and Strength. Never reindex the field.
    pub fn preview_through(mut self, count: usize) -> Result<Self, &'static str> {
        self.validate()?;
        if !(1..=self.plan.passes.len()).contains(&count) {
            return Err("Choose a pass in the current optical stack.");
        }
        self.plan.passes.truncate(count);
        Ok(self)
    }

    pub fn with_strength(mut self, strength: f32) -> Result<Self, &'static str> {
        self.strength = strength;
        self.validate()?;
        Ok(self)
    }

    pub fn strength(&self) -> f32 {
        self.strength
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        self.plan.validate()?;
        if !unit(self.strength) || ![self.contrast, self.saturation].into_iter().all(|v| (0.0..=2.0).contains(&v)) {
            return Err("Invalid optical mix.");
        }
        Ok(())
    }

    /// Prepare a texture-resident screen chain for a linear compositor. Only row gains
    /// and column masks cross the host boundary. Apply each mask in order, preserving
    /// alpha and clearing RGB at zero alpha. The host must supply admitted pixels.
    /// Other valid plans return None so the host can use the ordinary renderer.
    pub fn screen_patterns(&self, size: [usize; 2], scale: f32) -> Result<Option<Vec<ScanPattern>>, &'static str> {
        self.validate()?;
        Self::admit(size[0], size[1])?;
        if !scale.is_finite() || scale <= 0.0 {
            return Err("Invalid optical scale.");
        }
        if self.contrast != 1.0
            || self.saturation != 1.0
            || self.strength != 1.0
            || !self.passes().iter().all(|p| matches!(p, Pass::Raster { .. } | Pass::Crt { split: 0, .. }))
        {
            return Ok(None);
        }
        let mut patterns = Vec::with_capacity(self.passes().len());
        for &pass in self.passes() {
            patterns.push(match pass {
                Pass::Raster { lines, depth, phase, gain } => {
                    ScanPattern { columns: allocate(size[0], [1.0; 3])?, rows: ScanPattern::raster_rows(size, lines, depth, phase, gain)? }
                }
                Pass::Crt { pitch, scan, grille, split: 0 } => ScanPattern::new(size, pitch as usize, scan, grille, scale)?,
                _ => return Ok(None),
            });
        }
        Ok(Some(patterns))
    }

    /// Budget a private RGBA plane, a row ring and column sums before reading any pixels.
    pub fn admit(width: usize, height: usize) -> Result<(), &'static str> {
        if !(1..=SIDE).contains(&width) || !(1..=SIDE).contains(&height) || width * height > LIMIT {
            return Err("Optics accepts up to 4096 × 2304 pixels, at most 16384 on a side.");
        }
        Ok(())
    }

    /// Read immutable associated linear pixels. Keep the same working primaries and alpha.
    /// Returns a complete private plane or an error. Partial rows never reach the caller.
    pub fn render(
        &self,
        width: usize,
        height: usize,
        scale: f32,
        primaries: Primaries,
        read: impl Fn(usize) -> Pixel,
        stop: impl Fn() -> bool,
    ) -> Result<Vec<Pixel>, &'static str> {
        self.render_using(width, height, scale, primaries, read, stop, |_, _, _| None).map(|(pixels, _)| pixels)
    }

    /// Compare an opt-in GPU proposal with the same decoded CPU plane. A differing
    /// component keeps the CPU result. No second input acquisition or conversion.
    pub fn render_checked(
        &self,
        size: [usize; 2],
        scale: f32,
        primaries: Primaries,
        read: impl Fn(usize) -> Pixel,
        stop: impl Fn() -> bool,
        comparison: Option<&Comparison>,
    ) -> Result<Vec<Pixel>, &'static str> {
        self.render_source(size, scale, primaries, (read, None), stop, comparison)
    }

    /// Consume a host-decoded plane instead of allocating a second RGBA image.
    /// Call `admit` before decoding, and keep the original source immutable until success.
    /// The reader must return the same decoded pixel for Strength below one. All input
    /// checks, color transforms, cancellation and proposal checks still run in this kit.
    pub fn render_decoded_checked(
        &self,
        size: [usize; 2],
        scale: f32,
        primaries: Primaries,
        decoded: Vec<Pixel>,
        original: impl Fn(usize) -> Pixel,
        stop: impl Fn() -> bool,
        comparison: Option<&Comparison>,
    ) -> Result<Vec<Pixel>, &'static str> {
        self.render_source(size, scale, primaries, (original, Some(Plane::Decoded(decoded))), stop, comparison)
    }

    fn prepare_pixel(&self, mut p: Pixel, k: [f32; 3]) -> Result<Pixel, &'static str> {
        if !unit(p[3]) || p[..3].iter().any(|v| !(-65504.0..=65504.0).contains(v)) {
            return Err(PIXEL_RANGE);
        }
        if p[3] == 0.0 {
            p = [0.0; 4];
        } else if self.contrast != 1.0 || self.saturation != 1.0 {
            let grey = luma(p, k);
            let pivot = 0.18 * p[3];
            for v in &mut p[..3] {
                *v = pivot + self.contrast * ((grey + self.saturation * (*v - grey)) - pivot);
            }
        }
        Ok(p)
    }

    /// Read an immutable, already authorized source by index. Decoding, range
    /// checks and color preparation share one pass into the private result.
    /// Only pixel reads may run concurrently. Stop and GPU hooks run on the caller.
    pub fn render_indexed_checked(
        &self,
        size: [usize; 2],
        scale: f32,
        primaries: Primaries,
        read: impl Fn(usize) -> Pixel + Sync,
        stop: impl Fn() -> bool,
        comparison: Option<&Comparison>,
    ) -> Result<Vec<Pixel>, &'static str> {
        let plane = self.indexed_plane(size, scale, primaries, &read, &stop)?;
        self.render_shared(size, scale, primaries, (read, plane), stop, comparison)
    }

    /// As render_decoded_checked, with a thread-safe reader for blending partial
    /// strength. GPU callbacks and cancellation stay on the calling thread.
    pub fn render_decoded_indexed_checked(
        &self,
        size: [usize; 2],
        scale: f32,
        primaries: Primaries,
        decoded: Vec<Pixel>,
        original: impl Fn(usize) -> Pixel + Sync,
        stop: impl Fn() -> bool,
        comparison: Option<&Comparison>,
    ) -> Result<Vec<Pixel>, &'static str> {
        self.render_shared(size, scale, primaries, (original, Some(Plane::Decoded(decoded))), stop, comparison)
    }

    fn render_shared(
        &self,
        size: [usize; 2],
        scale: f32,
        primaries: Primaries,
        source: (impl Fn(usize) -> Pixel + Sync, Option<Plane>),
        stop: impl Fn() -> bool,
        comparison: Option<&Comparison>,
    ) -> Result<Vec<Pixel>, &'static str> {
        #[cfg(feature = "parallel-optics")]
        if self.strength != 1.0 && size[0].saturating_mul(size[1]) >= 262144 && rayon::current_num_threads() > 1 {
            use rayon::prelude::*;
            self.validate()?;
            let (read, plane) = source;
            let full = self.clone().with_strength(1.0)?;
            let mut result = full.render_source(size, scale, primaries, (&read, plane), &stop, comparison)?;
            for (block, values) in result.chunks_mut(65536).enumerate() {
                check(&stop)?;
                values.par_iter_mut().enumerate().with_min_len(1024).for_each(|(i, p)| {
                    self.blend(p, read(block * 65536 + i));
                });
            }
            check(&stop)?;
            return Ok(result);
        }
        self.render_source(size, scale, primaries, source, stop, comparison)
    }

    /// Blend a previously rendered full-strength result into the original
    /// decoded surface. Both planes must share the same extent and primaries.
    /// The host checks identity of the input, pass list and color transform.
    pub fn mix_rendered(&self, original: &mut [Pixel], full: &[Pixel], stop: impl Fn() -> bool) -> Result<(), &'static str> {
        self.validate()?;
        if original.len() != full.len() || original.is_empty() || original.len() > LIMIT {
            return Err("The cached optical result does not match the source.");
        }
        let mix = |(dst, src): (&mut [Pixel], &[Pixel])| {
            for (p, &result) in dst.iter_mut().zip(src) {
                let mut q = result;
                if self.strength != 1.0 {
                    self.blend(&mut q, *p);
                }
                *p = q;
            }
        };
        for (dst, src) in original.chunks_mut(65536).zip(full.chunks(65536)) {
            check(&stop)?;
            #[cfg(feature = "parallel-optics")]
            if dst.len() >= 16384 && rayon::current_num_threads() > 1 {
                use rayon::prelude::*;
                dst.par_chunks_mut(2048).zip(src.par_chunks(2048)).for_each(mix);
                continue;
            }
            mix((dst, src));
        }
        check(&stop)
    }

    fn blend(&self, p: &mut Pixel, orig: Pixel) {
        // Preparation discarded hidden color. The immutable reader (or cached
        // original) can still contain it when mixing below full strength.
        if p[3] == 0.0 {
            *p = [0.0; 4];
            return;
        }
        for c in 0..3 {
            p[c] = if self.strength == 0.0 { orig[c] } else { orig[c] + self.strength * (p[c] - orig[c]) };
        }
    }

    /// Indexed input for a host that supplies its own proposal callback.
    /// Uses the same verification and return flag as [Self::render_using].
    pub fn render_indexed_using(
        &self,
        size: [usize; 2],
        scale: f32,
        primaries: Primaries,
        read: impl Fn(usize) -> Pixel + Sync,
        stop: impl Fn() -> bool,
        backend: impl FnOnce(&[Pass], [f32; 3], &[Pixel]) -> Option<Vec<Pixel>>,
    ) -> Result<(Vec<Pixel>, bool), &'static str> {
        let plane = self.indexed_plane(size, scale, primaries, &read, &stop)?;
        self.render_inner(size, scale, primaries, (read, plane), stop, backend, Verification::Direct)
    }

    /// Interactive proposals only. Recompute on CPU before adopting or exporting any result.
    /// The boolean reports backend acceptance after structural checks, without an RGB comparison.
    pub fn draft_indexed_using(
        &self,
        size: [usize; 2],
        scale: f32,
        primaries: Primaries,
        read: impl Fn(usize) -> Pixel + Sync,
        stop: impl Fn() -> bool,
        backend: impl FnOnce(&[Pass], [f32; 3], &[Pixel]) -> Option<Vec<Pixel>>,
    ) -> Result<(Vec<Pixel>, bool), &'static str> {
        let plane = self.indexed_plane(size, scale, primaries, &read, &stop)?;
        self.render_inner(size, scale, primaries, (read, plane), stop, backend, Verification::Draft)
    }

    fn indexed_plane(
        &self,
        size: [usize; 2],
        scale: f32,
        primaries: Primaries,
        read: &(impl Fn(usize) -> Pixel + Sync),
        stop: &impl Fn() -> bool,
    ) -> Result<Option<Plane>, &'static str> {
        #[cfg(not(feature = "parallel-optics"))]
        {
            let _ = (size, scale, primaries, read, stop);
            Ok(None)
        }
        #[cfg(feature = "parallel-optics")]
        {
            use rayon::prelude::*;
            use std::sync::atomic::{AtomicBool, Ordering};
            let [w, h] = size;
            Self::admit(w, h)?;
            let count = w * h;
            if count < 262_144 || rayon::current_num_threads() == 1 {
                return Ok(None);
            }
            self.validate()?;
            if !scale.is_finite() || scale <= 0. {
                return Err("Invalid optical scale.");
            }
            check(stop)?;
            let k = primaries.coefficients();
            let mut plane = Vec::new();
            plane.try_reserve_exact(count).map_err(|_| "Insufficient optical frame memory.")?;
            let invalid = AtomicBool::new(false);
            const BATCH: usize = 65_536;
            for start in (0..count).step_by(BATCH) {
                check(stop)?;
                let end = (start + BATCH).min(count);
                plane.par_extend((start..end).into_par_iter().with_min_len(1024).map(|i| {
                    self.prepare_pixel(read(i), k).unwrap_or_else(|_| {
                        invalid.store(true, Ordering::Relaxed);
                        [0.; 4]
                    })
                }));
                if invalid.load(Ordering::Relaxed) {
                    return Err(PIXEL_RANGE);
                }
            }
            Ok(Some(Plane::Prepared(plane)))
        }
    }

    fn render_source(
        &self,
        size: [usize; 2],
        scale: f32,
        primaries: Primaries,
        source: (impl Fn(usize) -> Pixel, Option<Plane>),
        stop: impl Fn() -> bool,
        comparison: Option<&Comparison>,
    ) -> Result<Vec<Pixel>, &'static str> {
        self.render_inner(
            size,
            scale,
            primaries,
            source,
            &stop,
            |passes, k, plane| match comparison?.dispatch {
                Dispatch::Native(run) => run(passes, k, size[0], plane, &stop),
                Dispatch::Scaled(run) => run(passes, k, size[0], scale, plane, &stop),
            },
            comparison.map_or(Verification::Direct, Verification::Compare),
        )
        .map(|v| v.0)
    }

    /// Hand the admitted, decoded input to a trusted backend. The fallback
    /// keeps the original private plane until a complete result passes the alpha and
    /// finiteness checks. For glow stacks also require every channel to match the CPU
    /// bits before Strength. The flag indicates an accepted proposal, not a speedup.
    pub fn render_using(
        &self,
        width: usize,
        height: usize,
        scale: f32,
        primaries: Primaries,
        read: impl Fn(usize) -> Pixel,
        stop: impl Fn() -> bool,
        backend: impl FnOnce(&[Pass], [f32; 3], &[Pixel]) -> Option<Vec<Pixel>>,
    ) -> Result<(Vec<Pixel>, bool), &'static str> {
        self.render_inner([width, height], scale, primaries, (read, None), stop, backend, Verification::Direct)
    }

    fn render_inner(
        &self,
        [width, height]: [usize; 2],
        scale: f32,
        primaries: Primaries,
        (read, decoded): (impl Fn(usize) -> Pixel, Option<Plane>),
        stop: impl Fn() -> bool,
        backend: impl FnOnce(&[Pass], [f32; 3], &[Pixel]) -> Option<Vec<Pixel>>,
        policy: Verification<'_>,
    ) -> Result<(Vec<Pixel>, bool), &'static str> {
        let comparison = match policy {
            Verification::Compare(c) => Some(c),
            _ => None,
        };
        self.validate()?;
        Self::admit(width, height)?;
        if !scale.is_finite() || scale <= 0.0 {
            return Err("Invalid optical scale.");
        }
        check(&stop)?;
        let k = primaries.coefficients();
        let prepare = |p| self.prepare_pixel(p, k);
        let mut pixels = match decoded {
            #[cfg(feature = "parallel-optics")]
            Some(Plane::Prepared(pixels)) => pixels,
            Some(Plane::Decoded(mut plane)) => {
                if plane.len() != width * height {
                    return Err("Decoded plane does not match the optical frame.");
                }
                let prepare_chunk = |part: &mut [Pixel]| -> Result<(), &'static str> {
                    for p in part {
                        *p = prepare(*p)?;
                    }
                    Ok(())
                };
                #[cfg(feature = "parallel-optics")]
                let parallel = plane.len() >= 262144 && rayon::current_num_threads() > 1;
                #[cfg(not(feature = "parallel-optics"))]
                let parallel = false;
                for chunk in plane.chunks_mut(if parallel { 65536 } else { width }) {
                    check(&stop)?;
                    #[cfg(feature = "parallel-optics")]
                    if parallel {
                        use rayon::prelude::*;
                        chunk.par_chunks_mut(1024).try_for_each(prepare_chunk)?;
                        continue;
                    }
                    prepare_chunk(chunk)?;
                }
                plane
            }
            None => {
                let mut plane = Vec::new();
                plane.try_reserve_exact(width * height).map_err(|_| "Insufficient optical frame memory.")?;
                for y in 0..height {
                    check(&stop)?;
                    for x in 0..width {
                        plane.push(prepare(read(y * width + x))?);
                    }
                }
                plane
            }
        };
        let mut accelerated = false;
        let mut candidate = None;
        let native = scale == 1.0;
        let supports_scale = native
            || comparison.is_some_and(|c| matches!(c.dispatch, Dispatch::Scaled(_)))
            || !self.plan.passes.iter().any(|p| matches!(p, Pass::Crt { .. }));
        let scaled = |n, lo, hi| scaled_distance(n, scale, lo, hi);
        let adjust_grain = |cell: u8, amount: f32| {
            let size = cell as f32 * scale;
            (scaled(cell, 1, 32) as u8, amount * size.min(1.))
        };
        let mut adjusted;
        let passes = if !native && supports_scale {
            adjusted = self.plan.passes.clone();
            for pass in &mut adjusted {
                match pass {
                    Pass::Aperture { radius, .. } | Pass::Diffusion { radius, .. } | Pass::SoftGlow { radius, .. } | Pass::Bloom { radius, .. } => {
                        *radius = scaled(*radius, 1, 96) as u8
                    }
                    Pass::Grain { cell, amount, .. } => (*cell, *amount) = adjust_grain(*cell, *amount),
                    Pass::Crt { split, .. } => *split = scaled(*split, 0, 32) as u8,
                    _ => {}
                }
            }
            adjusted.as_slice()
        } else {
            self.plan.passes.as_slice()
        };
        if supports_scale
            && pixels.len() <= 2_097_152
            && let Some(result) = backend(passes, k, &pixels)
            && result.len() == pixels.len()
        {
            let mut valid = true;
            for (values, original) in result.chunks(width).zip(pixels.chunks(width)) {
                check(&stop)?;
                if values
                    .iter()
                    .zip(original)
                    .any(|(a, b)| a[3].to_bits() != b[3].to_bits() || (a[3] == 0.0 && a[..3] != [0.0; 3]) || !a.iter().all(|v| v.is_finite()))
                {
                    valid = false;
                    break;
                }
            }
            if valid && (comparison.is_some() || (matches!(policy, Verification::Direct) && passes.iter().any(|pass| pass.glow().is_some()))) {
                candidate = Some(result);
            } else if valid {
                pixels = result;
                accelerated = true;
            }
        }
        if !accelerated {
            for &pass in &self.plan.passes {
                check(&stop)?;
                match pass {
                    Pass::Lens { bend, fringe, shade } => glass::Lens { bend, fringe, shade }.apply(&mut pixels, width, &stop)?,
                    Pass::Grain { amount, chroma, cell, seed } => {
                        let (size, level) = adjust_grain(cell, amount);
                        glass::grain(&mut pixels, width, level, chroma, size as usize, seed, &stop)?;
                    }
                    Pass::Kernel { weights, amount, gain, bias } => convolve(&mut pixels, width, weights, amount, gain, bias, &stop)?,
                    Pass::Aperture { radius, threshold, knee, gain, tint, blades, angle, aspect } => {
                        aperture::Aperture {
                            light: Glow { radius: scaled(radius, 1, 96) as u8, threshold, knee, gain, tint },
                            blades,
                            angle,
                            aspect,
                        }
                        .apply(&mut pixels, width, k, &stop)?;
                    }
                    Pass::Diffusion { radius, threshold, knee, gain, tint, perceptual } => {
                        diffusion::Diffusion {
                            decay: diffusion_decay(scaled(radius, 1, 96) as u8),
                            k,
                            threshold,
                            knee,
                            tint: tint.map(|t| t * gain),
                            perceptual,
                        }
                        .apply(&mut pixels, width, &stop)?;
                    }
                    Pass::SoftGlow { radius, threshold, knee, gain, tint } => {
                        soft_glow(&mut pixels, width, scaled(radius, 1, 96), k, threshold, knee, tint.map(|t| t * gain), &stop)?
                    }
                    Pass::Bloom { radius, threshold, knee, gain, tint } => {
                        bloom(&mut pixels, width, scaled(radius, 1, 96), k, threshold, knee, tint.map(|t| t * gain), &stop)?
                    }
                    Pass::Outline { threshold, softness, gain, tint } => {
                        let light = tint.map(|t| t * gain);
                        if light != [0.; 3] {
                            outline(&mut pixels, width, k, threshold, softness, EdgeInk::Flat(light), &stop)?;
                        }
                    }
                    Pass::Contour { threshold, softness, gain, colors, vertical, alpha_edges, background } => {
                        let ink = EdgeInk::Ramp { colors: colors.map(|rgb| rgb.map(|v| v * gain)), vertical, alpha_edges, background };
                        outline(&mut pixels, width, k, threshold, softness, ink, &stop)?;
                    }
                    Pass::Raster { lines, depth, phase, gain } => {
                        let rows = ScanPattern::raster_rows([width, height], lines, depth, phase, gain)?;
                        for (row, level) in pixels.chunks_exact_mut(width).zip(rows) {
                            check(&stop)?;
                            for p in row {
                                for c in &mut p[..3] {
                                    *c *= level;
                                }
                            }
                        }
                    }
                    Pass::Crt { pitch, scan, grille, split } => {
                        crt(&mut pixels, width, pitch as usize, scan, grille, scaled(split, 0, 32), scale, &stop)?
                    }
                }
            }
        }
        // A later pass can amplify a small highlight difference. Compare the complete chain.
        let matched = if let Some(c) = comparison {
            c.compare(candidate.as_deref(), &pixels, &stop)?
        } else if let Some(image) = &candidate {
            let mut equal = true;
            for (row, reference) in image.chunks(width).zip(pixels.chunks(width)) {
                check(&stop)?;
                if row.iter().zip(reference).any(|(a, b)| a.map(f32::to_bits) != b.map(f32::to_bits)) {
                    equal = false;
                    break;
                }
            }
            equal
        } else {
            false
        };
        if matched && let Some(verified) = candidate {
            pixels = verified;
            accelerated = true;
        }
        if self.strength != 1.0 {
            for (y, row) in pixels.chunks_exact_mut(width).enumerate() {
                check(&stop)?;
                for (x, p) in row.iter_mut().enumerate() {
                    self.blend(p, read(y * width + x));
                }
            }
        }
        check(&stop)?;
        Ok((pixels, accelerated))
    }
}

fn dense_row(dst: &mut [Pixel], [top, middle, bottom]: [&[Pixel]; 3], weights: [f32; 9], amount: f32, gain: f32, bias: f32) {
    let last = dst.len() - 1;
    for (x, p) in dst.iter_mut().enumerate() {
        let left = x.saturating_sub(1);
        let right = (x + 1).min(last);
        let mut sum = [0.0; 3];
        let mut accumulate = |row: &[Pixel], offset: usize| {
            for c in 0..3 {
                sum[c] += weights[offset] * row[left][c];
                sum[c] += weights[offset + 1] * row[x][c];
                sum[c] += weights[offset + 2] * row[right][c];
            }
        };
        accumulate(top, 0);
        accumulate(middle, 3);
        accumulate(bottom, 6);
        for c in 0..3 {
            let filtered = sum[c] * gain + bias * p[3];
            p[c] += amount * (filtered - p[c]);
        }
    }
}

fn neighborhood<T: Copy + Sync>(
    pixels: &mut [Pixel],
    width: usize,
    blank: T,
    project: impl Fn(&[Pixel], &mut [T]),
    paint: impl Fn(usize, &mut [Pixel], [&[T]; 3]) + Sync,
    stop: &impl Fn() -> bool,
) -> Result<(), &'static str> {
    let height = pixels.len() / width;
    #[cfg(feature = "parallel-optics")]
    if pixels.len() >= 262144 && width >= 128 && rayon::current_num_threads() > 1 {
        use rayon::prelude::*;
        let batch = 65536 / width;
        let mut input = allocate((batch + 2) * width, blank)?;
        for y in (0..height).step_by(batch) {
            check(stop)?;
            let end = (y + batch).min(height);
            let next = (end + 1).min(height);
            let dst = &mut pixels[y * width..next * width];
            if y > 0 {
                input.copy_within(batch * width..(batch + 2) * width, 0);
            }
            let skip = usize::from(y > 0) * width;
            project(&dst[skip..], &mut input[width + skip..width + dst.len()]);
            if y == 0 {
                input.copy_within(width..2 * width, 0);
            }
            if end == height {
                input.copy_within(dst.len()..dst.len() + width, dst.len() + width);
            }
            check(stop)?;
            dst[..(end - y) * width].par_chunks_exact_mut(width).enumerate().for_each(|(i, row)| {
                paint(y + i, row, [i, i + 1, i + 2].map(|j| &input[j * width..][..width]));
            });
        }
        return check(stop);
    }
    let mut ring = allocate(3 * width, blank)?;
    for j in 0..=height {
        check(stop)?;
        if j < height {
            project(&pixels[j * width..][..width], &mut ring[j % 3 * width..][..width]);
        }
        if j != 0 {
            let y = j - 1;
            let rows = [y.saturating_sub(1), y, j.min(height - 1)].map(|i| &ring[i % 3 * width..][..width]);
            paint(y, &mut pixels[y * width..][..width], rows);
        }
    }
    Ok(())
}

fn convolve(
    pixels: &mut [Pixel],
    w: usize,
    weights: [f32; 9],
    amount: f32,
    gain: f32,
    bias: f32,
    stop: &impl Fn() -> bool,
) -> Result<(), &'static str> {
    if amount == 0.0 {
        return Ok(());
    }
    let dense = !weights.contains(&0.0);
    neighborhood(
        pixels,
        w,
        [0.0; 4],
        |src, dst| dst.copy_from_slice(src),
        |_, dst, rows| {
            let a = dst[0][3];
            if dense && a != 0.0 && rows.iter().all(|row| row.iter().all(|p| p[3] == a)) {
                dense_row(dst, rows, weights, amount, gain, bias);
                return;
            }
            for (x, p) in dst.iter_mut().enumerate() {
                let alpha = p[3];
                if alpha == 0.0 {
                    continue;
                }
                let columns = [x.saturating_sub(1), x, (x + 1).min(w - 1)];
                let mut sum = [0.0; 3];
                for (i, weight) in weights.iter().copied().enumerate() {
                    if weight == 0.0 {
                        continue;
                    }
                    let q = rows[i / 3][columns[i % 3]];
                    if q[3] == alpha {
                        for c in 0..3 {
                            sum[c] += weight * q[c];
                        }
                    } else {
                        let scale = if q[3] > alpha { alpha / q[3] } else { 1.0 };
                        let fill = 1.0 - (q[3] / alpha).min(1.0);
                        for c in 0..3 {
                            sum[c] += weight * (q[c] * scale + p[c] * fill);
                        }
                    }
                }
                for c in 0..3 {
                    let filtered = sum[c] * gain + bias * alpha;
                    p[c] += amount * (filtered - p[c]);
                }
            }
        },
        stop,
    )
}

// Two box sums give a triangular footprint. Only the horizontal result needs
// history. The second difference of the tent is +1, -2, +1 at offsets 0, n, 2n.
// Divide by the exact truncated weight at each border so a flat field stays flat.
fn tent_weight(i: usize, len: usize, n: usize) -> f64 {
    let missing = |distance: usize| {
        let k = n.saturating_sub(distance + 1);
        k * (k + 1) / 2
    };
    (n * n - missing(i) - missing(len - 1 - i)) as f64
}

#[derive(Clone, Copy, Default)]
struct Tent {
    slope: [f64; 3],
    sum: [f64; 3],
}

impl Tent {
    fn advance(&mut self, new: [f32; 3], middle: [f32; 3], old: [f32; 3]) {
        for c in 0..3 {
            self.slope[c] += f64::from(new[c]) - 2.0 * f64::from(middle[c]) + f64::from(old[c]);
            self.sum[c] += self.slope[c];
        }
    }
}

fn soft_glow(
    pixels: &mut [Pixel],
    w: usize,
    r: usize,
    k: [f32; 3],
    threshold: f32,
    knee: f32,
    tint: [f32; 3],
    stop: &impl Fn() -> bool,
) -> Result<(), &'static str> {
    if tint == [0.0; 3] {
        return Ok(());
    }
    let h = pixels.len() / w;
    let n = r + 1;
    let rows = (2 * n).min(h);
    let mut ring = allocate(rows * w, [0.0f32; 3])?;
    let mut light = allocate(w, [0.0f32; 3])?;
    let mut columns = allocate(w, Tent::default())?;
    let mut inverse = allocate(w, 0.0f64)?;
    for (x, v) in inverse.iter_mut().enumerate() {
        *v = 1.0 / tent_weight(x, w, n);
    }
    let black = [0.0; 3];
    for step in 0..h + r {
        check(stop)?;
        if step < h {
            for (out, &p) in light.iter_mut().zip(&pixels[step * w..][..w]) {
                let d = luma(p, k) - threshold * p[3];
                let span = knee * p[3];
                let gate = if span > 0.0 {
                    let t = (0.5 + 0.5 * d / span).clamp(0.0, 1.0);
                    t * t * (3.0 - 2.0 * t)
                } else if d >= 0.0 {
                    1.0
                } else {
                    0.0
                };
                *out = std::array::from_fn(|c| p[c].max(0.0) * gate);
            }
        }
        let slot = step % rows * w;
        let mid = step.checked_sub(n).filter(|&j| j < h).map(|j| j % rows * w);
        let old = step.checked_sub(2 * n).map(|j| j % rows * w);
        let mut line = Tent::default();
        let tap = |i: usize| light.get(i).copied().unwrap_or(black);
        if step < h {
            for i in 0..r {
                line.advance(tap(i), black, black);
            }
        }
        for (x, column) in columns.iter_mut().enumerate() {
            let mut value = black;
            let middle = mid.map_or(black, |j| ring[j + x]);
            let expired = old.map_or(black, |j| ring[j + x]);
            if step < h {
                line.advance(tap(x + r), tap(x.wrapping_sub(1)), tap(x.wrapping_sub(r + 2)));
                value = line.sum.map(|v| (v.max(0.0) * inverse[x]) as f32);
                ring[slot + x] = value;
            }
            column.advance(value, middle, expired);
        }
        if step >= r {
            let y = step - r;
            let weight = tent_weight(y, h, n) as f32;
            for (p, column) in pixels[y * w..][..w].iter_mut().zip(&columns) {
                let gain = p[3] / weight;
                for c in 0..3 {
                    p[c] += column.sum[c].max(0.0) as f32 * gain * tint[c];
                }
            }
        }
    }
    Ok(())
}

fn bloom(
    pixels: &mut [Pixel],
    w: usize,
    r: usize,
    k: [f32; 3],
    threshold: f32,
    knee: f32,
    tint: [f32; 3],
    stop: &impl Fn() -> bool,
) -> Result<(), &'static str> {
    if tint == [0.0; 3] {
        return Ok(());
    }
    let h = pixels.len() / w;
    let rows = (2 * r + 1).min(h);
    let mut ring = allocate(rows * w, [0.0f32; 3])?;
    let mut light = allocate(w, [0.0f32; 3])?;
    let mut columns = allocate(w, [0.0f64; 3])?;
    for step in 0..h + r {
        check(stop)?;
        let slot = step % rows * w;
        if step > 2 * r {
            let old = (step - 2 * r - 1) % rows * w;
            for (sum, p) in columns.iter_mut().zip(&ring[old..old + w]) {
                for i in 0..3 {
                    sum[i] -= p[i] as f64;
                }
            }
        }
        if step < h {
            for (out, &p) in light.iter_mut().zip(&pixels[step * w..][..w]) {
                let l = luma(p, k);
                let d = l - threshold * p[3];
                let soft = knee * p[3];
                let excess = if soft > 0.0 && d.abs() < soft { (d + soft).powi(2) / (4.0 * soft) } else { d.max(0.0) };
                let factor = if l > 0.0 { (excess / l).min(1.0) } else { 0.0 };
                *out = std::array::from_fn(|i| p[i].max(0.0) * factor);
            }
            let mut sum = [0.0f64; 3];
            for j in 0..w + r {
                for c in 0..3 {
                    if j > 2 * r {
                        sum[c] -= light[j - 2 * r - 1][c] as f64;
                    }
                    if j < w {
                        sum[c] += light[j][c] as f64;
                    }
                }
                if j >= r {
                    let x = j - r;
                    let n = ((j + 1).min(w) - x.saturating_sub(r)) as f64;
                    let v = sum.map(|s| (s / n) as f32);
                    ring[slot + x] = v;
                    for c in 0..3 {
                        columns[x][c] += v[c] as f64;
                    }
                }
            }
        }
        if step >= r {
            let y = step - r;
            let n = ((step + 1).min(h) - y.saturating_sub(r)) as f32;
            for (p, sum) in pixels[y * w..][..w].iter_mut().zip(&columns) {
                let gain = p[3] / n;
                for i in 0..3 {
                    p[i] += (sum[i].max(0.0) as f32) * gain * tint[i];
                }
            }
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum EdgeInk {
    Flat([f32; 3]),
    Ramp { colors: [[f32; 3]; 3], vertical: bool, alpha_edges: bool, background: f32 },
}

fn ramp(colors: [[f32; 3]; 3], i: usize, n: usize) -> [f32; 3] {
    if n == 1 {
        return colors[1];
    }
    let t = (2 * i) as f32 / (n - 1) as f32;
    let j = usize::from(t >= 1.);
    let f = t - j as f32;
    std::array::from_fn(|c| colors[j][c] * (1. - f) + colors[j + 1][c] * f)
}

fn outline(
    pixels: &mut [Pixel],
    w: usize,
    k: [f32; 3],
    threshold: f32,
    softness: f32,
    ink: EdgeInk,
    stop: &impl Fn() -> bool,
) -> Result<(), &'static str> {
    let h = pixels.len() / w;
    let alpha = matches!(ink, EdgeInk::Ramp { alpha_edges: true, .. });
    // The horizontal palette repeats on every row. Precompute once.
    let mut palette = Vec::new();
    if let EdgeInk::Ramp { vertical: false, colors, .. } = ink {
        palette = allocate(w, [0.; 3])?;
        for (x, rgb) in palette.iter_mut().enumerate() {
            *rgb = ramp(colors, x, w);
        }
    }
    neighborhood(
        pixels,
        w,
        0.0,
        |src, dst| {
            for (dest, p) in dst.iter_mut().zip(src) {
                *dest = if alpha { p[3] } else { luma(*p, k) };
            }
        },
        |y, row, [top, mid, bot]| {
            let (row_color, background) = match ink {
                EdgeInk::Flat(rgb) => (rgb, 1.),
                EdgeInk::Ramp { vertical, colors, background, .. } => (if vertical { ramp(colors, y, h) } else { [0.; 3] }, background),
            };
            for (x, p) in row.iter_mut().enumerate() {
                let l = x.saturating_sub(1);
                let r = (x + 1).min(w - 1);
                let across = |row: &[f32]| row[r] - row[l];
                let down = |i: usize| bot[i] - top[i];
                let dx = across(top) + 2.0 * across(mid) + across(bot);
                let dy = down(l) + 2.0 * down(x) + down(r);
                let edge = (((dx * dx + dy * dy).sqrt() * 0.25 - threshold) / softness).clamp(0.0, 1.0);
                let amount = edge * edge * (3.0 - 2.0 * edge) * p[3];
                let tint = palette.get(x).copied().unwrap_or(row_color);
                for c in 0..3 {
                    p[c] = p[c] * background + amount * tint[c];
                }
            }
        },
        stop,
    )
}

fn sample_period(prefix: &[f64], i: usize, scale: f32) -> f32 {
    let period = (prefix.len() - 1) as f64;
    let length = 1.0 / f64::from(scale).clamp(1e-6, 1e6);
    let area = |t: f64| {
        let cycles = (t / period).floor();
        let x = (t - cycles * period).clamp(0.0, period);
        let index = (x as usize).min(prefix.len() - 2);
        cycles * prefix[prefix.len() - 1] + prefix[index] + (x - index as f64) * (prefix[index + 1] - prefix[index])
    };
    ((area((i + 1) as f64 * length) - area(i as f64 * length)) / length).clamp(0.0, 1.0) as f32
}

/// Filtered column masks and row gains for one admitted CRT pass. These depend
/// only on display geometry, never on the source pixels.
pub struct ScanPattern {
    pub columns: Vec<[f32; 3]>,
    pub rows: Vec<f32>,
}

impl ScanPattern {
    /// Evaluate at pixel centers. Above one cycle per three samples, roll off the
    /// oscillation to the mean by Nyquist so a reduced preview cannot invent bands.
    pub fn raster_rows([w, h]: [usize; 2], lines: u16, depth: f32, phase: f32, gain: f32) -> Result<Vec<f32>, &'static str> {
        Stack::admit(w, h)?;
        if !(1..=2160).contains(&lines) || !unit(depth) || !unit(phase) || !(0.0..=2.0).contains(&gain) {
            return Err("Use 1–2160 screen lines, unit depth and phase, and gain up to two.");
        }
        let cycles = f64::from(lines) / h as f64;
        let t = (3.0 - 6.0 * cycles).clamp(0.0, 1.0);
        let response = t * t * (3.0 - 2.0 * t);
        let mut rows = allocate(h, 1.0)?;
        for (y, level) in rows.iter_mut().enumerate() {
            let position = (y as f64 + 0.5) * cycles + f64::from(phase);
            let modulation = (0.5 + 0.5 * response * (position * std::f64::consts::TAU).cos()) as f32;
            *level = gain * (1.0 - depth * modulation);
        }
        Ok(rows)
    }

    pub fn new([w, h]: [usize; 2], pitch: usize, scan: f32, grille: f32, scale: f32) -> Result<Self, &'static str> {
        Stack::admit(w, h)?;
        if !(2..=64).contains(&pitch) || !unit(scan) || !unit(grille) || !scale.is_finite() || scale <= 0.0 {
            return Err("Invalid scan pattern.");
        }
        let mut vertical = [0.0f64; 65];
        for y in 0..pitch {
            let wave = std::f32::consts::TAU * y as f32 / pitch as f32;
            vertical[y + 1] = vertical[y] + f64::from(1.0 - scan * (0.5 - 0.5 * wave.cos()));
        }
        let mut stripes = allocate(w, [1.0; 3])?;
        for c in 0..3 {
            let mut prefix = [0.0; 4];
            for x in 0..3 {
                prefix[x + 1] = prefix[x] + if x == c { 1.0 } else { f64::from(1.0 - grille) };
            }
            for (x, mask) in stripes.iter_mut().enumerate() {
                mask[c] = sample_period(&prefix, x, scale);
            }
        }
        let mut rows = allocate(h, 1.0)?;
        for (y, gain) in rows.iter_mut().enumerate() {
            *gain = sample_period(&vertical[..=pitch], y, scale);
        }
        Ok(Self { columns: stripes, rows })
    }
}

fn crt(
    pixels: &mut [Pixel],
    w: usize,
    pitch: usize,
    scan: f32,
    grille: f32,
    split: usize,
    scale: f32,
    stop: &impl Fn() -> bool,
) -> Result<(), &'static str> {
    let ScanPattern { columns: stripes, rows } = ScanPattern::new([w, pixels.len() / w], pitch, scan, grille, scale)?;
    let mut src = allocate(if split > 0 { w } else { 0 }, [0.0; 4])?;
    for (y, row) in pixels.chunks_exact_mut(w).enumerate() {
        check(stop)?;
        if split > 0 {
            src.copy_from_slice(row);
        }
        let gain = rows[y];
        for (x, p) in row.iter_mut().enumerate() {
            if split > 0 {
                for (c, i) in [(0, x.saturating_sub(split)), (2, (x + split).min(w - 1))] {
                    p[c] = src[i][c] * p[3].min(src[i][3]) / src[i][3].max(1e-8);
                }
            }
            for c in 0..3 {
                p[c] *= gain * stripes[x][c];
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod plane_tests {
    use super::*;
    #[test]
    fn glow_proposals_require_the_whole_plane_before_strength() {
        let tint = [1., 0.75, 0.25];
        let read = |i: usize| match i {
            0 => [12., 4., -0.25, 0.5],
            1 => [32., 0., -1., 0.],
            _ => [0.0625, 0.125, -0.125, 1.],
        };
        for pass in [
            Pass::Bloom { radius: 3, threshold: 0.5, knee: 0.2, gain: 2., tint },
            Pass::SoftGlow { radius: 3, threshold: 0.5, knee: 0.2, gain: 2., tint },
            Pass::Diffusion { radius: 3, threshold: 0.5, knee: 0.2, gain: 2., tint, perceptual: true },
        ] {
            let plan = Optics { version: 4, passes: vec![pass] };
            let full = plan.bind(None, 1., 1., 1.).unwrap();
            let cpu = |stack: &Stack| stack.render(41, 25, 0.75, Primaries::Rec2020, read, || false).unwrap();
            let reference = cpu(&full);
            let (draft, used) =
                full.draft_indexed_using([41, 25], 0.75, Primaries::Rec2020, read, || false, |_, _, input| Some(input.to_vec())).unwrap();
            assert!(used);
            assert_ne!(draft, reference);
            assert!(reference[0][0] > 12.);
            assert!(reference[2][0] > read(2)[0]);
            for strength in [0., 0.375, 1.] {
                let stack = full.clone().with_strength(strength).unwrap();
                let expected = cpu(&stack);
                assert_eq!(expected[1], [0.; 4]);
                let mut cached: Vec<_> = (0..reference.len()).map(read).collect();
                stack.mix_rendered(&mut cached, &reference, || false).unwrap();
                assert_eq!(cached, expected);
                for fault in 0..7 {
                    let mut proposal = reference.clone();
                    match fault {
                        0 => (),
                        1 => proposal[1024][0] = f32::from_bits(proposal[1024][0].to_bits() + 1),
                        2 => proposal[1][1] = 1.,
                        3 => proposal[0][3] = 1.,
                        4 => proposal[0][0] = f32::NAN,
                        5 => proposal.truncate(1024),
                        _ => proposal.push([0.; 4]),
                    }
                    let (actual, accepted) =
                        stack.render_indexed_using([41, 25], 0.75, Primaries::Rec2020, read, || false, |_, _, _| Some(proposal)).unwrap();
                    assert_eq!(accepted, fault == 0);
                    assert_eq!(actual.len(), expected.len());
                    assert!(actual.iter().zip(&expected).all(|(a, b)| a.map(f32::to_bits) == b.map(f32::to_bits)));
                }
            }
        }
    }

    #[test]
    fn screen_patterns_keep_pass_order_and_refuse_nonlocal_sampling() {
        let mut plan = Optics {
            version: 3,
            passes: vec![Pass::Raster { lines: 3, depth: 0.65, phase: 0.1, gain: 1.1 }, Pass::Crt { pitch: 4, scan: 0.35, grille: 0.45, split: 0 }],
        };
        let stack = plan.bind(None, 1.0, 1.0, 1.0).unwrap();
        let size = [31, 17];
        for scale in [1.0, 0.375] {
            let patterns = stack.screen_patterns(size, scale).unwrap().unwrap();
            let mut pixels = vec![[1.1, 0.25, -0.2, 0.7]; 31 * 17];
            let expected = stack.render_indexed_checked(size, scale, Primaries::Rec709, |i| pixels[i], || false, None).unwrap();
            for pattern in patterns {
                for (row, gain) in pixels.as_chunks_mut::<31>().0.iter_mut().zip(pattern.rows) {
                    for (p, col) in row.iter_mut().zip(&pattern.columns) {
                        for i in 0..3 {
                            p[i] *= gain * col[i];
                        }
                    }
                }
            }
            assert_eq!(pixels, expected);
        }
        assert!(stack.with_strength(0.5).unwrap().screen_patterns(size, 1.0).unwrap().is_none());
        if let Pass::Crt { split, .. } = &mut plan.passes[1] {
            *split = 1;
        }
        assert!(plan.bind(None, 1.0, 1.0, 1.0).unwrap().screen_patterns(size, 1.0).unwrap().is_none());
    }

    #[test]
    fn keyed_glow_preserves_pass_identity_and_rejects_invalid_changes_atomically() {
        let mut stack = Optics {
            version: 4,
            passes: vec![
                Pass::Crt { pitch: 4, scan: 0.2, grille: 0., split: 0 },
                Pass::Diffusion { radius: 7, threshold: 0.4, knee: 0.2, gain: 1., tint: [1.; 3], perceptual: true },
            ],
        }
        .bind(None, 1., 1., 0.7)
        .unwrap();
        let light = stack.passes()[1].glow().unwrap();
        let original = stack.clone();
        for invalid in [Glow { radius: 0, ..light }, Glow { gain: f32::NAN, ..light }, Glow { tint: [1.1; 3], ..light }] {
            assert!(stack.set_glow(1, invalid).is_err());
        }
        assert!(stack.set_glow(0, light).is_err());
        assert!(stack.set_glow(2, light).is_err());
        assert_eq!(stack, original);
        stack.set_glow(1, Glow { radius: 13, ..light }).unwrap();
        assert!(matches!(stack.passes()[1], Pass::Diffusion { perceptual: true, radius: 13, .. }));
        assert_eq!(stack.passes()[0], original.passes()[0]);
        assert_eq!(stack.strength(), original.strength());
    }

    #[cfg(feature = "parallel-optics")]
    #[test]
    fn indexed_prepare_keeps_bits_and_rejects_before_dispatch() {
        use std::{
            cell::Cell,
            sync::atomic::{AtomicUsize, Ordering},
        };
        let pool = rayon::ThreadPoolBuilder::new().num_threads(3).build().unwrap();
        pool.install(|| {
            let plan = Optics { version: 3, passes: vec![Pass::Raster { lines: 49, depth: 0.8, phase: 0.27, gain: 1.1 }] };
            let (w, h) = (769, 373);
            let read = |i: usize| {
                let a = (i % 7) as f32 / 6.;
                [a * (i % 17) as f32, -1.25 * a, 0.375 * a, a]
            };
            for strength in [1., 0.45] {
                let stack = plan.bind(None, 1.15, 0.78, strength).unwrap();
                let serial = stack.render(w, h, 0.5, Primaries::Rec2020, read, || false).unwrap();
                let prepared = stack.render_indexed_checked([w, h], 0.5, Primaries::Rec2020, read, || false, None).unwrap();
                let decoded = stack
                    .render_decoded_indexed_checked([w, h], 0.5, Primaries::Rec2020, (0..w * h).map(read).collect(), read, || false, None)
                    .unwrap();
                assert!(serial.iter().zip(decoded).all(|(a, b)| a.map(f32::to_bits) == b.map(f32::to_bits)));
                assert_eq!(serial.len(), prepared.len());
                for (left, right) in serial.iter().zip(prepared) {
                    assert_eq!(left.map(f32::to_bits), right.map(f32::to_bits));
                }
            }
            let stack = plan.bind(None, 1., 1., 1.).unwrap();
            let attempted = Cell::new(false);
            for i in [0, 65_535, 65_536, w * h - 1] {
                let result = stack.render_indexed_using(
                    [w, h],
                    1.,
                    Primaries::DisplayP3,
                    |j| if i == j { [0., f32::INFINITY, 0., 1.] } else { read(j) },
                    || false,
                    |_, _, _| {
                        attempted.set(true);
                        None
                    },
                );
                assert_eq!(result.unwrap_err(), PIXEL_RANGE);
                assert!(!attempted.get());
            }
            let reads = AtomicUsize::new(0);
            let caller = std::thread::current().id();
            let result = stack.render_indexed_checked(
                [w, h],
                1.,
                Primaries::Rec709,
                |i| {
                    reads.fetch_add(1, Ordering::Relaxed);
                    read(i)
                },
                || {
                    assert_eq!(std::thread::current().id(), caller);
                    reads.load(Ordering::Relaxed) > 0
                },
                None,
            );
            assert!(result.is_err());
            assert_eq!(reads.load(Ordering::Relaxed), 65_536);
            assert!(stack.render_indexed_checked([usize::MAX, h], 1., Primaries::Rec709, |_| unreachable!(), || false, None).is_err());
        });
    }

    #[cfg(feature = "parallel-optics")]
    #[test]
    fn neighborhood_batches_keep_source_halos_and_cancel_on_owner() {
        let serial = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
        let parallel = rayon::ThreadPoolBuilder::new().num_threads(3).build().unwrap();
        for (w, h) in [(1024, 257), (773, 359), (16384, 16)] {
            let pixels: Vec<_> = (0..w * h)
                .map(|i| {
                    let a = if i / w % 7 == 0 { (i % 5) as f32 * 0.25 } else { 1.0 };
                    [a * ((i % 43) as f32 - 16.5), -0.23 * a, a * (i % 11) as f32, a]
                })
                .collect();
            let run = || {
                let mut p = pixels.clone();
                convolve(&mut p, w, [0.125; 9], 0.85, 1.1, -0.02, &|| false).unwrap();
                let ink = EdgeInk::Ramp { colors: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]], vertical: true, alpha_edges: false, background: 0.75 };
                outline(&mut p, w, [0.2, 0.7, 0.1], 0.01, 0.5, ink, &|| false).unwrap();
                p
            };
            let expected = serial.install(run);
            let actual = parallel.install(run);
            assert!(actual.iter().zip(expected).all(|(a, b)| a.map(f32::to_bits) == b.map(f32::to_bits)));
            parallel.install(|| {
                let owner = std::thread::current().id();
                let checks = std::cell::Cell::new(0);
                let mut p = pixels.clone();
                assert!(
                    convolve(&mut p, w, [0.125; 9], 1., 1., 0., &|| {
                        assert_eq!(owner, std::thread::current().id());
                        checks.set(checks.get() + 1);
                        checks.get() == 3
                    })
                    .is_err()
                );
                assert_eq!(p.last(), pixels.last());
            });
        }
    }

    #[test]
    fn dense_kernel_preserves_order_and_falls_back_at_coverage_changes() {
        for (w, h) in [(1usize, 1usize), (2, 8), (37, 11)] {
            let src: Vec<Pixel> = (0..w * h)
                .map(|i| {
                    let a = if i == 4 * w + w / 2 {
                        0.
                    } else if i / w < 7 {
                        1.
                    } else {
                        0.375
                    };
                    [a * ((i % 29) as f32 - 8.5), a * (i % 13) as f32 * 0.13, -a * 0.01, a]
                })
                .collect();
            for weights in [[0.0625, 0.125, 0.0625, 0.125, 0.25, 0.125, 0.0625, 0.125, 0.0625], [-0.73, 0.1, 0.4, 0.9, 1.2, -0.51, 0.3, 0.4, -0.01]] {
                let mut actual = src.clone();
                convolve(&mut actual, w, weights, 0.65, 1.1, -0.02, &|| false).unwrap();
                for (i, &p) in src.iter().enumerate() {
                    let mut expected = p;
                    if p[3] != 0.0 {
                        let mut sum = [0.; 3];
                        for (j, weight) in weights.into_iter().enumerate() {
                            let y = (i / w + j / 3).saturating_sub(1).min(h - 1);
                            let x = (i % w + j % 3).saturating_sub(1).min(w - 1);
                            let q = src[y * w + x];
                            for c in 0..3 {
                                let tap = if q[3] == p[3] {
                                    q[c]
                                } else {
                                    let scale = if q[3] > p[3] { p[3] / q[3] } else { 1. };
                                    q[c] * scale + p[c] * (1. - (q[3] / p[3]).min(1.))
                                };
                                sum[c] += weight * tap;
                            }
                        }
                        for c in 0..3 {
                            expected[c] += 0.65 * (sum[c] * 1.1 + -0.02 * p[3] - p[c]);
                        }
                    }
                    assert_eq!(actual[i].map(f32::to_bits), expected.map(f32::to_bits));
                }
            }
        }
    }

    #[test]
    fn gradient_contours_distinguish_a_black_cutout_from_a_brightness_step() {
        let colors = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
        let render = |vertical, alpha_edges, cutout| {
            let pass = Pass::Contour { threshold: 0.1, softness: 0.3, gain: 1., colors, background: 0., vertical, alpha_edges };
            let plan = Optics { version: 6, passes: vec![pass] }.bind(None, 1., 1., 1.).unwrap();
            let input = |i: usize| {
                let active = if vertical { i % 5 >= 2 } else { i / 5 >= 2 };
                if cutout {
                    [0., 0., 0., if active { 1. } else { 0. }]
                } else if active {
                    [1.; 4]
                } else {
                    [0., 0., 0., 1.]
                }
            };
            assert!(plan.render(5, 5, 1., Primaries::Rec709, input, || true).is_err());
            plan.render(5, 5, 1., Primaries::Rec709, input, || false).unwrap()
        };
        for vertical in [false, true] {
            let cut = render(vertical, true, true);
            let edge = render(vertical, false, false);
            for i in 0..25 {
                let (axis, across) = if vertical { (i / 5, i % 5) } else { (i % 5, i / 5) };
                let color = ramp(colors, axis, 5);
                assert_eq!(cut[i][3], if across >= 2 { 1. } else { 0. });
                assert_eq!(cut[i][..3], if across == 2 { color } else { [0.; 3] });
                assert_eq!(edge[i][..3], if matches!(across, 1 | 2) { color } else { [0.; 3] });
            }
            for p in render(vertical, true, false).into_iter().chain(render(vertical, false, true)) {
                assert_eq!(p[..3], [0.; 3]);
            }
        }
        assert_eq!(ramp(colors, 0, 1), colors[1]);
        assert_eq!(ramp(colors, 1, 5), [0.5, 0.5, 0.]);
    }

    #[test]
    fn rolling_glow_matches_direct_normalized_tents_including_edges_and_alpha() {
        for (w, h, r) in [(1usize, 1usize, 96usize), (1, 11, 2), (16, 1, 3), (19, 23, 1), (8, 5, 4), (5, 7, 96), (37, 39, 8)] {
            let input: Vec<Pixel> = (0..w * h)
                .map(|i| {
                    let a = [1.0, 0.375, 0.0, 0.8][i % 4];
                    [a * ((i * 13 % 71) as f32 / 16.0), -0.03 * a, 0.075 * a, a]
                })
                .collect();
            let mut result = input.clone();
            let tint = [1.0, 0.8, 0.6];
            soft_glow(&mut result, w, r, [1.0, 0.0, 0.0], 0.5, 0.25, tint, &|| false).unwrap();
            for y in 0..h {
                for x in 0..w {
                    let mut light = [0.0f64; 3];
                    let mut total = 0.0;
                    for j in y.saturating_sub(r)..h.min(y + r + 1) {
                        for i in x.saturating_sub(r)..w.min(x + r + 1) {
                            let q = input[j * w + i];
                            let weight = ((r + 1 - i.abs_diff(x)) * (r + 1 - j.abs_diff(y))) as f64;
                            total += weight;
                            if q[3] > 0.0 {
                                let t = ((q[0] / q[3] - 0.25) / 0.5).clamp(0.0, 1.0);
                                for c in 0..3 {
                                    light[c] += weight * f64::from(q[c].max(0.0) * t * t * (3.0 - 2.0 * t));
                                }
                            }
                        }
                    }
                    let a = input[y * w + x];
                    let b = result[y * w + x];
                    assert_eq!(a[3], b[3]);
                    for c in 0..3 {
                        let direct = a[c] + a[3] * tint[c] * (light[c] / total) as f32;
                        assert!((b[c] - direct).abs() < 1e-6, "{w}x{h} radius {r} at ({x},{y}) {b:?} vs {direct}");
                    }
                }
            }
        }
    }

    #[test]
    fn line_screen_fits_the_frame_and_removes_unresolvable_bands() {
        for h in [1080, 2160] {
            let rows = ScanPattern::raster_rows([1, h], 360, 0.5, 0.0, 1.2).unwrap();
            let period = h / 360;
            assert!(rows[0] < rows[period / 2]);
            assert!(rows.iter().zip(&rows[period..]).all(|(a, b)| (a - b).abs() < 1e-6));
        }
        let tiny = ScanPattern::raster_rows([1, 181], 360, 0.5, 0.25, 1.0).unwrap();
        assert!(tiny.iter().all(|&v| v == 0.75));
        assert!(ScanPattern::raster_rows([1, 100], 0, 1.0, 0.0, 1.0).is_err());
    }

    #[test]
    fn decoded_plane_keeps_storage_and_matches_the_scalar_path() {
        let input: Vec<Pixel> = (0..91).map(|i| [i as f32 / 11.0, -0.03, 0.4, if i % 3 == 0 { 0.25 } else { 1.0 }]).collect();
        let plan = Optics { version: 2, passes: vec![Pass::Crt { pitch: 3, scan: 0.55, grille: 0.2, split: 1 }] };
        for strength in [0.0, 0.35, 1.0] {
            let stack = plan.bind(None, 0.9, 1.3, strength).unwrap();
            let expected = stack.render(13, 7, 0.7, Primaries::DisplayP3, |i| input[i], || false).unwrap();
            let plane = input.clone();
            let ptr = plane.as_ptr();
            let rendered = stack
                .render_decoded_checked(
                    [13, 7],
                    0.7,
                    Primaries::DisplayP3,
                    plane,
                    |i| {
                        assert_ne!(strength, 1.0);
                        input[i]
                    },
                    || false,
                    None,
                )
                .unwrap();
            assert_eq!(rendered.as_ptr(), ptr);
            assert_eq!(rendered, expected);
        }
    }

    #[test]
    fn decoded_plane_refuses_bad_extent_nan_and_cancellation() {
        let stack = Optics { version: 1, passes: vec![Pass::Crt { pitch: 2, scan: 0.3, grille: 0.0, split: 0 }] }.bind(None, 1.0, 1.0, 1.0).unwrap();
        let run = |plane, cancel| stack.render_decoded_checked([1, 1], 1.0, Primaries::Rec709, plane, |_| unreachable!(), || cancel, None);
        assert!(run(vec![], false).is_err());
        assert!(run(vec![[f32::NAN, 0.0, 0.0, 1.0]], false).is_err());
        assert!(run(vec![[0.0; 4]], true).is_err());
    }
}
