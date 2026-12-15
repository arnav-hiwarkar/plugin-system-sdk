#[cfg(feature = "lab")]
use craft_glow_host::{Refusal as GlowError, render};

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    Layout,
    InvalidColor,
    InvalidControls,
    Lost,
    #[cfg(feature = "lab")]
    Glow(GlowError),
}

#[cfg(feature = "lab")]
#[derive(Debug, PartialEq)]
pub struct Composite {
    pub center: (usize, usize),
    pub pixels: Vec<[f32; 4]>,
}

pub use craft_brush_pack::holdout::Holdout;

#[cfg(feature = "lab")]
pub fn follow(width: usize, frame: &[[f32; 4]], mask: &[u8], previous: (usize, usize)) -> Result<Composite, Refusal> {
    let (x, y) = previous;
    if !(1..=512).contains(&width)
        || !frame.len().is_multiple_of(width)
        || frame.len() != mask.len()
        || frame.len() / width > 512
        || x >= width
        || y >= frame.len() / width
    {
        return Err(Refusal::Layout);
    }
    if frame.iter().any(|&[r, g, b, a]| a != 1.0 || ![r, g, b].into_iter().all(|v| (0.0..=16.0).contains(&v))) {
        return Err(Refusal::InvalidColor);
    }
    let center = peak(width, frame, previous, 8, 0.8, std::convert::identity)?;
    let mut light = Vec::with_capacity(frame.len());
    for j in 0..frame.len() {
        let d = (j % width).abs_diff(center.0).pow(2) + (j / width).abs_diff(center.1).pow(2);
        let v = 4.0 * (1.0 - d as f32 / 25.0).max(0.0);
        light.push([v, 0.8 * v, 0.4 * v, 1.0]);
    }
    let mut pixels = render(width, frame.len() / width, &light, 1.0, false, 16 * 1024 * 1024).map_err(Refusal::Glow)?;
    for ((out, src), &coverage) in pixels.iter_mut().zip(frame).zip(mask) {
        if coverage == 0 {
            *out = *src;
        } else {
            for c in 0..3 {
                out[c] = src[c] + out[c] * (f32::from(coverage) / 255.0);
            }
        }
    }
    Ok(Composite { center, pixels })
}

fn peak(
    width: usize,
    frame: &[[f32; 4]],
    anchor: (usize, usize),
    search: usize,
    threshold: f32,
    decode: impl Fn([f32; 4]) -> [f32; 4],
) -> Result<(usize, usize), Refusal> {
    let (ax, ay) = anchor;
    let mut best = None;
    for y in ay.saturating_sub(search)..=ay.saturating_add(search).min(frame.len() / width - 1) {
        let row2 = y.abs_diff(ay).pow(2);
        let half = (search * search - row2).isqrt();
        for x in ax.saturating_sub(half)..=ax.saturating_add(half).min(width - 1) {
            let distance = x.abs_diff(ax).pow(2) + row2;
            let [r, g, b, a] = decode(frame[y * width + x]);
            if a <= 0.0 || a > 1.0 {
                continue;
            }
            let luma = r * 0.25 + g * 0.5 + b * 0.25;
            if luma.is_finite() && luma >= threshold && best.is_none_or(|(peak, d, _)| luma > peak || (luma == peak && distance < d)) {
                best = Some((luma, distance, (x, y)));
            }
        }
    }
    best.map(|(_, _, xy)| xy).ok_or(Refusal::Lost)
}

/// A local lens light. Distances are in raster pixels. Set search to zero to place
/// the light directly, or pass an animated anchor to follow the brightest nearby point.
#[derive(Clone, Copy, Debug)]
pub struct Flare {
    pub search: usize,
    pub threshold: f32,
    pub radius: f32,
    pub intensity: f32,
    pub color: [f32; 3],
    pub streak: f32,
    pub angle_radians: f32,
    pub ring: f32,
}

impl Flare {
    /// Add a core, soft halo, diffraction ring and directional streak in place.
    /// The frame is associated linear RGBA. The optional coverage plane is row-major.
    /// Alpha and pixels outside the light stay unchanged. A refusal writes nothing.
    pub fn apply(&self, width: usize, frame: &mut [[f32; 4]], mask: Option<&[u8]>, anchor: (usize, usize)) -> Result<(usize, usize), Refusal> {
        self.apply_encoded(width, frame, mask, anchor, std::convert::identity, std::convert::identity)
    }

    /// Decode only samples needed for search and lighting. Encode only changed pixels.
    /// Both transforms must preserve alpha and use associated color.
    pub fn apply_encoded(
        &self,
        width: usize,
        frame: &mut [[f32; 4]],
        mask: Option<&[u8]>,
        anchor: (usize, usize),
        decode: impl Fn([f32; 4]) -> [f32; 4],
        encode: impl Fn([f32; 4]) -> [f32; 4],
    ) -> Result<(usize, usize), Refusal> {
        if mask.is_some_and(|m| m.len() != frame.len()) {
            return Err(Refusal::Layout);
        }
        self.apply_projected(width, frame, anchor, |x, y| mask.map_or(1.0, |m| f32::from(m[y * width + x]) / 255.0), decode, encode)
    }

    /// Query the light multiplier only inside the footprint. Highlight search still sees the layer.
    pub fn apply_projected(
        &self,
        width: usize,
        frame: &mut [[f32; 4]],
        anchor: (usize, usize),
        transmission: impl Fn(usize, usize) -> f32,
        decode: impl Fn([f32; 4]) -> [f32; 4],
        encode: impl Fn([f32; 4]) -> [f32; 4],
    ) -> Result<(usize, usize), Refusal> {
        if width == 0 || !frame.len().is_multiple_of(width) || anchor.0 >= width || anchor.1 >= frame.len() / width {
            return Err(Refusal::Layout);
        }
        if self.search > 512
            || !(0.0..=16.0).contains(&self.threshold)
            || !(0.5..=512.0).contains(&self.radius)
            || !(0.0..=16.0).contains(&self.intensity)
            || !self.color.iter().all(|v| (0.0..=1.0).contains(v))
            || !(0.0..=1.0).contains(&self.streak)
            || !(0.0..=1.0).contains(&self.ring)
            || !self.angle_radians.is_finite()
        {
            return Err(Refusal::InvalidControls);
        }
        let (cx, cy) = if self.search == 0 { anchor } else { peak(width, frame, anchor, self.search, self.threshold, &decode)? };
        if self.intensity == 0.0 {
            return Ok((cx, cy));
        }
        let reach = (self.radius * if self.streak > 0.0 { 3.0 } else { 1.0 }).ceil() as usize;
        let (sin, cos) = self.angle_radians.sin_cos();
        let inv = 1.0 / self.radius;
        let cutoff = if self.streak > 0.0 { 9.0 } else { 1.0 };
        for y in cy.saturating_sub(reach)..=cy.saturating_add(reach).min(frame.len() / width - 1) {
            let dy = (y as f32 - cy as f32) * inv;
            let remaining = cutoff - dy * dy;
            if remaining <= 0.0 {
                continue;
            }
            let half = if width <= 1 << 23 { reach.min((remaining.sqrt() * self.radius).ceil() as usize + 1) } else { reach };
            let left = cx.saturating_sub(half);
            let right = cx.saturating_add(half).min(width - 1);
            let start = y * width + left;
            for (offset, p) in frame[start..=y * width + right].iter_mut().enumerate() {
                if p[3] <= 0.0 || p[3] > 1.0 || !p[3].is_finite() {
                    continue;
                }
                let dx = ((left + offset) as f32 - cx as f32) * inv;
                let d2 = dx * dx + dy * dy;
                let mut add = 0.0;
                if d2 < 1.0 {
                    let halo = (1.0 - d2).powi(3);
                    let ring = (1.0 - ((d2 - 0.49) * 14.0).abs()).max(0.0);
                    add = halo * (0.18 + 1.0 / (1.0 + 160.0 * d2)) + self.ring * ring * ring * 0.25;
                }
                if self.streak > 0.0 && d2 < 9.0 {
                    let across = dy * cos - dx * sin;
                    add += self.streak * (1.0 - d2 / 9.0).powi(3) / (1.0 + 1400.0 * across * across);
                }
                if add <= 0.0 {
                    continue;
                }
                let amount = add * self.intensity * p[3] * transmission(left + offset, y).clamp(0.0, 1.0);
                if amount > 0.0 {
                    let linear = decode(*p);
                    let mut lit = linear;
                    for (lane, color) in lit[..3].iter_mut().zip(self.color) {
                        *lane += color * amount;
                    }
                    if lit != linear {
                        let encoded = encode(lit);
                        p[..3].copy_from_slice(&encoded[..3]);
                    }
                }
            }
        }
        Ok((cx, cy))
    }
}

/// Sample a normalized motion curve. The editor maps these to native light keys over one layer.
/// Source repeats elapsed fraction on xyz. Output is x, y and an intensity multiplier.
pub fn motion(field: &craft_field::Field) -> Result<[[f32; 3]; 65], &'static str> {
    let mut curve = std::array::from_fn(|i| [i as f32 / 64.0; 3]);
    field.prepare(curve.len(), 1)?.row(0, &mut curve)?;
    Ok(curve)
}

/// Editable native light controls before or after modulation by one output sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightStyle {
    pub color: [f32; 3],
    pub radius: f32,
    pub streak: f32,
    pub ring: f32,
}

pub struct LightTrack {
    pub path: [[f32; 3]; 65],
    pub styles: Option<[LightStyle; 65]>,
}

impl LightStyle {
    /// Bake one track for both the author sample and editor keyframes.
    pub fn track(self, field: &craft_field::Field) -> Result<LightTrack, &'static str> {
        if !field.has_outputs() {
            return Ok(LightTrack { path: motion(field)?, styles: None });
        }
        let mut path = std::array::from_fn(|i| [i as f32 / 64.0; 3]);
        let mut styles = [craft_field::Appearance { tint: [1.0; 3], shape: [1.0; 3] }; 65];
        field.series(&mut path, &mut styles)?;
        let styles = styles.map(|craft_field::Appearance { tint, shape: [size, streak, ring] }| Self {
            color: std::array::from_fn(|i| self.color[i] * tint[i]),
            radius: (self.radius * size).max(0.5),
            streak: self.streak * streak,
            ring: self.ring * ring,
        });
        Ok(LightTrack { path, styles: Some(styles) })
    }
}
