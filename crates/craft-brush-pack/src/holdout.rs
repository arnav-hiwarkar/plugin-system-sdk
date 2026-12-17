use crate::{Brush, Mask, Refusal, StrokePoint};

/// A layer-space coverage plane. White blocks light. The longest side has 256 samples.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Holdout(Mask);

const SIDE: usize = 256;
const MAX: usize = SIDE * SIDE;
const INVALID: Refusal = Refusal::Bounds("invalid holdout data");

impl Holdout {
    pub fn new(extent: [f64; 2]) -> Result<Self, Refusal> {
        if extent.iter().any(|s| !s.is_finite() || *s <= 0.0) {
            return Err(INVALID);
        }
        let longest = extent[0].max(extent[1]);
        let [w, h] = extent.map(|s| (s / longest * SIDE as f64).round().clamp(1.0, SIDE as f64) as usize);
        Mask::new(w, h).map(Self)
    }

    pub fn mask(&self) -> &Mask {
        &self.0
    }

    /// Preflight a complete gesture before changing any coverage.
    pub fn stroke(&mut self, brush: &Brush, points: &[StrokePoint]) -> Result<(), Refusal> {
        let dabs = brush.dabs(points)?;
        let mut limit = 4 * 1024 * 1024_usize;
        for dab in &dabs {
            let side = 2 * dab.radius.ceil() as usize + 1;
            let cost = side.min(self.0.width) * side.min(self.0.height);
            limit = limit.checked_sub(cost).ok_or(Refusal::Stroke("brush area budget exceeded"))?;
        }
        for dab in &dabs {
            self.0.stamp(dab, brush.0.hardness);
        }
        Ok(())
    }

    /// A saved native edit contains only measured coverage. No pointer history or package data.
    pub fn encode(&self) -> String {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut result = format!("H1/{}/{}/", self.0.width, self.0.height);
        let mut data = self.0.data.as_slice();
        while let Some(&first) = data.first() {
            let count = data.iter().take(256).take_while(|&&v| v == first).count();
            for v in [(count - 1) as u8, first] {
                result.push(HEX[usize::from(v >> 4)] as char);
                result.push(HEX[usize::from(v & 15)] as char);
            }
            data = &data[count..];
        }
        result
    }

    pub fn decode(text: &str) -> Result<Self, Refusal> {
        if text.len() > 4 * MAX + 11 {
            return Err(INVALID);
        }
        let mut parts = text.strip_prefix("H1/").ok_or(INVALID)?.splitn(3, '/');
        let mut side = || parts.next().and_then(|s| s.parse::<usize>().ok()).filter(|&s| (1..=SIDE).contains(&s)).ok_or(INVALID);
        let (w, h) = (side()?, side()?);
        let data = parts.next().ok_or(INVALID)?;
        if w.max(h) != SIDE || !data.len().is_multiple_of(4) || data.len() > 4 * w * h {
            return Err(INVALID);
        }
        let mut pixels = Vec::with_capacity(w * h);
        for group in data.as_bytes().as_chunks::<4>().0 {
            let word = std::str::from_utf8(group)
                .ok()
                .filter(|s| s.bytes().all(|c| c.is_ascii_hexdigit()))
                .and_then(|s| u16::from_str_radix(s, 16).ok())
                .ok_or(INVALID)?;
            let end = pixels.len() + usize::from(word >> 8) + 1;
            if end > w * h {
                return Err(INVALID);
            }
            pixels.resize(end, word as u8);
        }
        if pixels.len() != w * h {
            return Err(INVALID);
        }
        let rows = pixels
            .chunks_exact(w)
            .map(|row| match (row.iter().position(|&p| p != 0), row.iter().rposition(|&p| p != 0)) {
                (Some(a), Some(b)) => [a as u16, (b + 1) as u16],
                _ => [u16::MAX, 0],
            })
            .collect();
        Ok(Self(Mask { width: w, height: h, data: pixels, rows }))
    }

    /// Sample light transmission at buffer pixel centers, including a layer offset and render scale.
    pub fn projection(&self, origin: [f64; 2], extent: [f64; 2]) -> Result<impl Fn(usize, usize) -> f32 + '_, Refusal> {
        let m = &self.0;
        if !origin.into_iter().all(f64::is_finite) || extent.iter().any(|s| !s.is_finite() || *s <= 0.0) {
            return Err(INVALID);
        }
        let scale = [m.width as f64 / extent[0], m.height as f64 / extent[1]];
        let bias = [(0.5 - origin[0]) * scale[0] - 0.5, (0.5 - origin[1]) * scale[1] - 0.5];
        if !scale.into_iter().chain(bias).all(f64::is_finite) {
            return Err(INVALID);
        }
        Ok(move |x, y| {
            let px = x as f64 * scale[0] + bias[0];
            let py = y as f64 * scale[1] + bias[1];
            if px < -0.5 || py < -0.5 || px >= m.width as f64 - 0.5 || py >= m.height as f64 - 0.5 {
                return 1.0;
            }
            let (u, v) = (px.max(0.0) as f32, py.max(0.0) as f32);
            let x0 = (u as usize).min(m.width - 1);
            let y0 = (v as usize).min(m.height - 1);
            let x1 = (x0 + 1).min(m.width - 1);
            let y1 = (y0 + 1).min(m.height - 1);
            let row = |r: usize| {
                let a = f32::from(m.data[r * m.width + x0]);
                let b = f32::from(m.data[r * m.width + x1]);
                a + (b - a) * (u - x0 as f32)
            };
            let top = row(y0);
            1.0 - (top + (row(y1) - top) * (v - y0 as f32)) / 255.0
        })
    }
}
