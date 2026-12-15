//! Ordered linear-light passes. Only typed numbers survive review and native persistence.
use serde::{Deserialize, Serialize};
type Pixel = [f32; 4];
type Native = fn(&[Pass], [f32; 3], usize, &[Pixel], &dyn Fn() -> bool) -> Option<Vec<Pixel>>;
type Scaled = fn(&[Pass], [f32; 3], usize, f32, &[Pixel], &dyn Fn() -> bool) -> Option<Vec<Pixel>>;

#[derive(Clone, Copy)]
enum Dispatch {
    Native(Native),
    Scaled(Scaled),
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
    Bloom { radius: u8, threshold: f32, knee: f32, gain: f32, tint: [f32; 3] },
    Outline { threshold: f32, softness: f32, gain: f32, tint: [f32; 3] },
    Kernel { weights: [f32; 9], amount: f32, gain: f32, bias: f32 },
    Crt { pitch: u8, scan: f32, grille: f32, split: u8 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Optics {
    pub version: u8,
    pub passes: Vec<Pass>,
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
        if !matches!(self.version, 1 | 2) || !(1..=4).contains(&self.passes.len()) {
            return Err("Use optics v1 or v2 with one to four passes.");
        }
        for &p in &self.passes {
            let valid = match p {
                Pass::Bloom { radius, threshold, knee, gain, tint } => {
                    (1..=96).contains(&radius)
                        && (0.0..=16.0).contains(&threshold)
                        && (0.0..=4.0).contains(&knee)
                        && (0.0..=8.0).contains(&gain)
                        && tint.into_iter().all(unit)
                }
                Pass::Outline { threshold, softness, gain, tint } => {
                    (0.0..=16.0).contains(&threshold)
                        && (0.001..=4.0).contains(&softness)
                        && (0.0..=8.0).contains(&gain)
                        && tint.into_iter().all(unit)
                }
                Pass::Kernel { weights, amount, gain, bias } => {
                    self.version == 2
                        && unit(amount)
                        && (0.0..=2.0).contains(&gain)
                        && (-2.0..=2.0).contains(&bias)
                        && weights.iter().map(|w| w.abs()).sum::<f32>() <= 16.0
                }
                Pass::Crt { pitch, scan, grille, split } => (2..=64).contains(&pitch) && unit(scan) && unit(grille) && split <= 32,
            };
            if !valid {
                return Err("Check optical radius, light, threshold, tint and scanline ranges.");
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
                    Pass::Kernel { amount, gain, bias, .. } => {
                        *amount *= a;
                        *gain *= b;
                        *bias *= c;
                    }
                    Pass::Bloom { radius, threshold, gain, .. } => {
                        *radius = ((*radius as f32 * c).round() as u8).max(1);
                        *threshold *= b;
                        *gain *= a;
                    }
                    Pass::Outline { threshold, softness, gain, .. } => {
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

impl Stack {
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
        self.render_source(size, scale, primaries, (original, Some(decoded)), stop, comparison)
    }

    fn render_source(
        &self,
        size: [usize; 2],
        scale: f32,
        primaries: Primaries,
        source: (impl Fn(usize) -> Pixel, Option<Vec<Pixel>>),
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
            comparison,
        )
        .map(|v| v.0)
    }

    /// Hand the admitted, decoded input to a trusted backend. The fallback
    /// keeps the original private plane until a complete result has passed the alpha checks.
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
        self.render_inner([width, height], scale, primaries, (read, None), stop, backend, None)
    }

    fn render_inner(
        &self,
        [width, height]: [usize; 2],
        scale: f32,
        primaries: Primaries,
        (read, decoded): (impl Fn(usize) -> Pixel, Option<Vec<Pixel>>),
        stop: impl Fn() -> bool,
        backend: impl FnOnce(&[Pass], [f32; 3], &[Pixel]) -> Option<Vec<Pixel>>,
        comparison: Option<&Comparison>,
    ) -> Result<(Vec<Pixel>, bool), &'static str> {
        self.validate()?;
        Self::admit(width, height)?;
        if !scale.is_finite() || scale <= 0.0 {
            return Err("Invalid optical scale.");
        }
        check(&stop)?;
        let k = primaries.coefficients();
        let prepare = |mut p: Pixel| {
            if !unit(p[3]) || p[..3].iter().any(|v| !(-65504.0..=65504.0).contains(v)) {
                return Err("Optics requires finite half-float range RGB and unit alpha.");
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
        };
        let mut pixels = if let Some(mut plane) = decoded {
            if plane.len() != width * height {
                return Err("Decoded plane does not match the optical frame.");
            }
            for row in plane.chunks_exact_mut(width) {
                check(&stop)?;
                for p in row {
                    *p = prepare(*p)?;
                }
            }
            plane
        } else {
            let mut plane = Vec::new();
            plane.try_reserve_exact(width * height).map_err(|_| "Insufficient optical frame memory.")?;
            for y in 0..height {
                check(&stop)?;
                for x in 0..width {
                    plane.push(prepare(read(y * width + x))?);
                }
            }
            plane
        };
        let mut accelerated = false;
        let mut candidate = None;
        let native = scale == 1.0;
        let supports_scale = native
            || comparison
                .is_some_and(|c| matches!(c.dispatch, Dispatch::Scaled(_)) || !self.plan.passes.iter().any(|p| matches!(p, Pass::Crt { .. })));
        let scaled = |n: u8, lo: usize, hi: usize| ((n as f32 * scale).round() as usize).clamp(lo, hi);
        let mut adjusted;
        let passes = if !native && supports_scale {
            adjusted = self.plan.passes.clone();
            for pass in &mut adjusted {
                match pass {
                    Pass::Bloom { radius, .. } => *radius = scaled(*radius, 1, 96) as u8,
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
                if values.iter().zip(original).any(|(a, b)| a[3] != b[3] || !a.iter().all(|v| v.is_finite())) {
                    valid = false;
                    break;
                }
            }
            if valid && comparison.is_some() {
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
                    Pass::Kernel { weights, amount, gain, bias } => convolve(&mut pixels, width, weights, amount, gain, bias, &stop)?,
                    Pass::Bloom { radius, threshold, knee, gain, tint } => {
                        bloom(&mut pixels, width, scaled(radius, 1, 96), k, threshold, knee, tint.map(|t| t * gain), &stop)?
                    }
                    Pass::Outline { threshold, softness, gain, tint } => {
                        outline(&mut pixels, width, k, threshold, softness, tint.map(|t| t * gain), &stop)?
                    }
                    Pass::Crt { pitch, scan, grille, split } => {
                        crt(&mut pixels, width, pitch as usize, scan, grille, scaled(split, 0, 32), scale, &stop)?
                    }
                }
            }
        }
        if let Some(c) = comparison
            && c.compare(candidate.as_deref(), &pixels, &stop)?
            && let Some(verified) = candidate
        {
            pixels = verified;
            accelerated = true;
        }
        if self.strength != 1.0 {
            for (y, row) in pixels.chunks_exact_mut(width).enumerate() {
                check(&stop)?;
                for (x, p) in row.iter_mut().enumerate() {
                    let orig = read(y * width + x);
                    for c in 0..3 {
                        p[c] = if self.strength == 0.0 { orig[c] } else { orig[c] + self.strength * (p[c] - orig[c]) };
                    }
                }
            }
        }
        check(&stop)?;
        Ok((pixels, accelerated))
    }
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
    let h = pixels.len() / w;
    let mut ring = allocate(w * 3, [0.0; 4])?;
    for j in 0..=h {
        check(stop)?;
        if j < h {
            ring[j % 3 * w..][..w].copy_from_slice(&pixels[j * w..][..w]);
        }
        if j == 0 {
            continue;
        }
        let y = j - 1;
        let rows = [y.saturating_sub(1) % 3 * w, y % 3 * w, j.min(h - 1) % 3 * w];
        for (x, p) in pixels[y * w..][..w].iter_mut().enumerate() {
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
                let q = ring[rows[i / 3] + columns[i % 3]];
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

fn outline(
    pixels: &mut [Pixel],
    w: usize,
    k: [f32; 3],
    threshold: f32,
    softness: f32,
    tint: [f32; 3],
    stop: &impl Fn() -> bool,
) -> Result<(), &'static str> {
    if tint == [0.0; 3] {
        return Ok(());
    }
    let h = pixels.len() / w;
    let mut ring = allocate(3 * w, 0.0f32)?;
    for j in 0..=h {
        check(stop)?;
        if j < h {
            for (dest, p) in ring[j % 3 * w..][..w].iter_mut().zip(&pixels[j * w..][..w]) {
                *dest = luma(*p, k);
            }
        }
        if j == 0 {
            continue;
        }
        let y = j - 1;
        let top = y.saturating_sub(1) % 3 * w;
        let mid = y % 3 * w;
        let bot = j.min(h - 1) % 3 * w;
        for (x, p) in pixels[y * w..][..w].iter_mut().enumerate() {
            let l = x.saturating_sub(1);
            let r = (x + 1).min(w - 1);
            let across = |i: usize| ring[i + r] - ring[i + l];
            let down = |i: usize| ring[bot + i] - ring[top + i];
            let dx = across(top) + 2.0 * across(mid) + across(bot);
            let dy = down(l) + 2.0 * down(x) + down(r);
            let edge = (((dx * dx + dy * dy).sqrt() * 0.25 - threshold) / softness).clamp(0.0, 1.0);
            let amount = edge * edge * (3.0 - 2.0 * edge) * p[3];
            for c in 0..3 {
                p[c] += amount * tint[c];
            }
        }
    }
    Ok(())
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
