use craft_glow_host::{Refusal as GlowError, render};

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    Layout,
    InvalidColor,
    Lost,
    Glow(GlowError),
}

#[derive(Debug, PartialEq)]
pub struct Composite {
    pub center: (usize, usize),
    pub pixels: Vec<[f32; 4]>,
}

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
    let mut best = None;
    for (i, &[r, g, b, a]) in frame.iter().enumerate() {
        if a != 1.0 || ![r, g, b].into_iter().all(|v| (0.0..=16.0).contains(&v)) {
            return Err(Refusal::InvalidColor);
        }
        let distance = (i % width).abs_diff(x).pow(2) + (i / width).abs_diff(y).pow(2);
        let luma = (r + 2.0 * g + b) * 0.25;
        if distance <= 64 && luma >= 0.8 && best.is_none_or(|(peak, d, _)| luma > peak || (luma == peak && distance < d)) {
            best = Some((luma, distance, i));
        }
    }
    let (_, _, i) = best.ok_or(Refusal::Lost)?;
    let center = (i % width, i / width);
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
