//! An explicitly periodic motion source with no dependence on the previous frame.
use super::Pattern;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Motion {
    pub pattern: Pattern,
    pub period: [u16; 2],
    pub frames: u16,
    /// Whole tile widths and heights travelled in one cycle.
    pub travel: [i8; 2],
}

#[derive(Debug)]
pub struct Prepared {
    size: [usize; 2],
    frames: u16,
    travel: [i8; 2],
    premultiplied: Vec<[f32; 4]>,
}

const CANCELLED: &str = "Loop generation cancelled.";

impl Motion {
    pub fn validate(&self) -> Result<(), &'static str> {
        self.pattern.validate()?;
        if !self.period.iter().all(|p| (8..=512).contains(p)) {
            return Err("Choose a tile between 8 and 512 pixels on each axis.");
        }
        if !(2..=1800).contains(&self.frames) || !self.travel.iter().all(|n| (-8..=8).contains(n)) {
            return Err("Choose 2 to 1800 frames and travel up to eight tiles per axis.");
        }
        Ok(())
    }

    pub fn prepare(&self, mut cancelled: impl FnMut() -> bool) -> Result<Prepared, &'static str> {
        self.validate()?;
        if cancelled() {
            return Err(CANCELLED);
        }
        let [width, height] = self.period.map(usize::from);
        let mut pixels = Vec::new();
        pixels.try_reserve_exact(width * height).map_err(|_| "Cannot allocate the motion tile.")?;
        for y in 0..height {
            let v = (y as f64 + 0.5) / height as f64;
            for x in 0..width {
                if x.is_multiple_of(64) && cancelled() {
                    return Err(CANCELLED);
                }
                let [r, g, b, a] = self.pattern.sample((x as f64 + 0.5) / width as f64, v).linear_srgba;
                pixels.push([r * a, g * a, b * a, a]);
            }
        }
        Ok(Prepared { size: [width, height], frames: self.frames, travel: self.travel, premultiplied: pixels })
    }
}

impl Prepared {
    /// Integer coordinates are full-size pixel centers. Interpolate associated color across the seam.
    pub fn sample_linear(&self, frame: f64, xy: [f64; 2]) -> [f32; 4] {
        if !frame.is_finite() || !xy.iter().all(|n| n.is_finite()) {
            return [0.; 4];
        }
        let duration = f64::from(self.frames);
        let phase = frame.rem_euclid(duration) / duration;
        let axis = |i: usize| {
            let len = self.size[i];
            let p = (xy[i] - phase * f64::from(self.travel[i]) * len as f64).rem_euclid(len as f64);
            let a = p as usize % len;
            (a, (a + 1) % len, p.fract() as f32)
        };
        let (x0, x1, u) = axis(0);
        let (y0, y1, v) = axis(1);
        let row = |y: usize| {
            let a = self.premultiplied[y * self.size[0] + x0];
            let b = self.premultiplied[y * self.size[0] + x1];
            std::array::from_fn::<_, 4, _>(|i| a[i] * (1. - u) + b[i] * u)
        };
        let (a, b) = (row(y0), row(y1));
        let [r, g, b, alpha] = std::array::from_fn(|i| a[i] * (1. - v) + b[i] * v);
        if alpha > 0. { [r / alpha, g / alpha, b / alpha, alpha] } else { [0.; 4] }
    }

    /// Write straight sRGB at a requested preview scale. Discard output on cancellation.
    pub fn render_rgba8(
        &self,
        frame: u64,
        canvas: [u32; 2],
        size: [u32; 2],
        out: &mut [u8],
        mut cancelled: impl FnMut() -> bool,
    ) -> Result<(), &'static str> {
        let pixels = u64::from(size[0]) * u64::from(size[1]);
        if canvas.contains(&0) || size.contains(&0) || pixels > 8_847_360 || out.len() as u64 != pixels * 4 {
            return Err("Use a nonempty canvas and an exact RGBA buffer with at most 8847360 pixels.");
        }
        let frame = (frame % u64::from(self.frames)) as f64;
        let [width, height] = size.map(|n| n as usize);
        let center = |p: usize, i: usize| (p as f64 + 0.5) * f64::from(canvas[i]) / f64::from(size[i]) - 0.5;
        let [tw, th] = self.size;
        let bytes = width * 4;
        for y in 0..height {
            if cancelled() {
                return Err(CANCELLED);
            }
            let start = y * bytes;
            if size[1] == canvas[1] && y >= th {
                let src = (y % th) * bytes;
                out.copy_within(src..src + bytes, start);
                continue;
            }
            let row = &mut out[start..start + bytes];
            let columns = if size[0] == canvas[0] { tw.min(width) } else { width };
            for x in 0..columns {
                if x.is_multiple_of(256) && cancelled() {
                    return Err(CANCELLED);
                }
                let [r, g, b, a] = self.sample_linear(frame, [center(x, 0), center(y, 1)]);
                row[4 * x..4 * x + 4].copy_from_slice(&[srgb(r), srgb(g), srgb(b), byte(a)]);
            }
            let mut used = columns * 4;
            while used < bytes {
                let batch = used.min(bytes - used);
                row.copy_within(..batch, used);
                used += batch;
            }
        }
        if cancelled() {
            return Err(CANCELLED);
        }
        Ok(())
    }
}

fn byte(v: f32) -> u8 {
    (v * 255.).round() as u8
}
fn srgb(v: f32) -> u8 {
    byte(if v <= 0.0031308 { 12.92 * v } else { 1.055 * v.powf(1. / 2.4) - 0.055 })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn motion() -> Motion {
        Motion {
            period: [9, 8],
            frames: 7,
            travel: [-2, 1],
            pattern: Pattern {
                seed: 423,
                cells: [2, 3],
                detail: 0.5,
                threshold: 0.4,
                feather: 0.3,
                relief: 0.1,
                low_linear_srgba: [0., 0., 0., 0.],
                high_linear_srgba: [1., 0.5, 0., 1.],
            },
        }
    }

    #[test]
    fn arbitrary_seeks_and_partial_repeats_agree_with_point_sampling() {
        let tile = motion().prepare(|| false).unwrap();
        let mut frame = vec![0; 23 * 17 * 4];
        for n in [4, 2, u64::MAX, 0, 4] {
            tile.render_rgba8(n, [23, 17], [23, 17], &mut frame, || false).unwrap();
            for (i, p) in frame.as_chunks::<4>().0.iter().enumerate() {
                let [r, g, b, a] = tile.sample_linear((n % 7) as f64, [(i % 23) as f64, (i / 23) as f64]);
                assert_eq!(*p, [srgb(r), srgb(g), srgb(b), byte(a)]);
            }
        }
        assert_eq!(tile.sample_linear(-0.5, [0., 1.]), tile.sample_linear(6.5, [9., 9.]));
    }

    #[test]
    fn transparent_color_does_not_bleed_into_a_moving_edge() {
        let mut tile = motion().prepare(|| false).unwrap();
        tile.premultiplied[0] = [0.; 4];
        tile.premultiplied[1] = [0., 0.5, 0., 0.5];
        assert_eq!(tile.sample_linear(0., [0.5, 0.]), [0., 1., 0., 0.25]);
        assert_eq!(tile.sample_linear(f64::NAN, [0., 0.]), [0.; 4]);
    }

    #[test]
    fn rejects_bad_size_before_write_and_checks_cancellation() {
        let mut m = motion();
        let t = m.prepare(|| false).unwrap();
        let mut out = [17; 4];
        assert!(t.render_rgba8(0, [4; 2], [u32::MAX; 2], &mut out, || false).is_err());
        assert!(t.render_rgba8(0, [4; 2], [1; 2], &mut out, || true).is_err());
        assert_eq!(out, [17; 4]);
        assert!(m.prepare(|| true).is_err());
        m.travel[0] = i8::MIN;
        assert!(m.validate().is_err());
    }
}
