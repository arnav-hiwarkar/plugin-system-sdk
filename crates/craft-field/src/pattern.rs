//! Periodic relief and straight linear-sRGB paint from one seeded field.
use serde::{Deserialize, Serialize};

mod motion;
pub use motion::{Motion, Prepared};

/// A repeatable tile. Each palette entry is straight linear-sRGB plus linear alpha.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pattern {
    pub seed: u32,
    pub cells: [u16; 2],
    pub detail: f32,
    pub threshold: f32,
    pub feather: f32,
    pub relief: f32,
    pub low_linear_srgba: [f32; 4],
    pub high_linear_srgba: [f32; 4],
}

/// Straight colour, scalar height and signed unit normal (+X right, +Y down, +Z out).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Texel {
    pub linear_srgba: [f32; 4],
    pub height: f32,
    pub normal: [f32; 3],
}

impl Pattern {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !self.cells.iter().all(|n| (1..=256).contains(n)) {
            return Err("Use 1 to 256 cells per axis.");
        }
        if !(0.0..=1.0).contains(&self.detail)
            || !(0.0..=1.0).contains(&self.threshold)
            || !(0.005..=0.5).contains(&self.feather)
            || !(0.0..=1.0).contains(&self.relief)
        {
            return Err("Use detail, threshold and relief in [0,1] and feather in [0.005,0.5].");
        }
        if !self.low_linear_srgba.iter().chain(&self.high_linear_srgba).all(|v| (0.0..=1.0).contains(v)) {
            return Err("Use linear colour and alpha channels in [0,1].");
        }
        Ok(())
    }

    /// Fill a tightly packed rectangle in global pixel coordinates. Discard output on cancellation.
    pub fn render_region(
        &self,
        period: [u32; 2],
        origin: [i32; 2],
        size: [u32; 2],
        output: &mut [Texel],
        mut cancelled: impl FnMut() -> bool,
    ) -> Result<(), &'static str> {
        self.validate()?;
        let [width, height] = size;
        if !period.iter().all(|n| (1..=65536).contains(n))
            || width == 0
            || height == 0
            || u64::from(width) * u64::from(height) > 1_048_576
            || output.len() as u64 != u64::from(width) * u64::from(height)
        {
            return Err("Use periods of 1 to 65536 pixels and an exact buffer of 1 to 1048576 texels.");
        }
        let coordinate = |axis: usize, offset: usize| {
            let span = i64::from(period[axis]);
            let pixel = (i64::from(origin[axis]) + offset as i64).rem_euclid(span);
            (pixel as f64 + 0.5) / span as f64
        };
        for (y, row) in output.chunks_exact_mut(width as usize).enumerate() {
            let v = coordinate(1, y);
            for (x, pixel) in row.iter_mut().enumerate() {
                if x.is_multiple_of(64) && cancelled() {
                    return Err("Pattern generation cancelled.");
                }
                *pixel = self.sample(coordinate(0, x), v);
            }
        }
        if cancelled() {
            return Err("Pattern generation cancelled.");
        }
        Ok(())
    }

    /// Render one horizontal span with the same wrapping and cancellation as a region.
    pub fn render_row(&self, period: [u32; 2], origin: [i32; 2], output: &mut [Texel], cancelled: impl FnMut() -> bool) -> Result<(), &'static str> {
        let width = u32::try_from(output.len()).map_err(|_| "Pattern row too wide.")?;
        self.render_region(period, origin, [width, 1], output, cancelled)
    }

    fn sample(&self, u: f64, v: f64) -> Texel {
        let gain = f64::from(self.detail) * 0.5;
        let mut sum = [0.0; 3];
        let mut weight = 1.0;
        let mut total = 0.0;
        for octave in 0..3 {
            let [nx, ny] = self.cells.map(|n| u32::from(n) << octave);
            let (x, tx, dx) = axis(u, nx);
            let (y, ty, dy) = axis(v, ny);
            let corner = |i, j| noise(self.seed, octave, i % nx, j % ny);
            let a = corner(x, y);
            let b = corner(x + 1, y);
            let c = corner(x, y + 1);
            let d = corner(x + 1, y + 1);
            let top = a + tx * (b - a);
            let bottom = c + tx * (d - c);
            sum[0] += weight * (top + ty * (bottom - top));
            sum[1] += weight * dx * ((1.0 - ty) * (b - a) + ty * (d - c));
            sum[2] += weight * dy * (bottom - top);
            total += weight;
            weight *= gain;
        }
        let [h, du, dv] = sum.map(|s| s / total);
        let t = (0.5 + (h - f64::from(self.threshold)) / (2.0 * f64::from(self.feather))).clamp(0.0, 1.0);
        let paint = t * t * (3.0 - 2.0 * t);
        let x = -du * f64::from(self.relief);
        let y = -dv * f64::from(self.relief);
        let length = (x * x + y * y + 1.0).sqrt();
        Texel {
            linear_srgba: std::array::from_fn(|i| {
                let lo = f64::from(self.low_linear_srgba[i]);
                let hi = f64::from(self.high_linear_srgba[i]);
                (lo + paint * (hi - lo)) as f32
            }),
            height: h as f32,
            normal: [x, y, 1.0].map(|n| (n / length) as f32),
        }
    }
}

fn axis(position: f64, count: u32) -> (u32, f64, f64) {
    let p = position * f64::from(count);
    let t = p.fract();
    (p as u32, t * t * (3.0 - 2.0 * t), 6.0 * t * (1.0 - t) * f64::from(count))
}

fn noise(seed: u32, octave: u32, x: u32, y: u32) -> f64 {
    let mut bits = seed.wrapping_mul(0x9e37_79b9) ^ ((octave << 20) | (y << 10) | x);
    bits = (bits ^ (bits >> 16)).wrapping_mul(0x7feb_352d);
    bits = (bits ^ (bits >> 15)).wrapping_mul(0x846c_a68b);
    f64::from(bits ^ (bits >> 16)) / f64::from(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pattern() -> Pattern {
        Pattern {
            seed: 7319,
            cells: [7, 5],
            detail: 0.72,
            threshold: 0.49,
            feather: 0.09,
            relief: 0.075,
            low_linear_srgba: [0.012, 0.058, 0.092, 0.0],
            high_linear_srgba: [0.23, 0.88, 0.65, 1.0],
        }
    }

    #[test]
    fn rows_match_wrapped_crops_in_every_channel() {
        let p = pattern();
        let mut tile = [Texel::default(); 17 * 11];
        p.render_region([17, 11], [0, 0], [17, 11], &mut tile, || false).unwrap();
        let mut row = [Texel::default(); 42];
        for y in -13i32..24 {
            p.render_row([17, 11], [-20, y], &mut row, || false).unwrap();
            for (x, pixel) in row.iter().enumerate() {
                assert_eq!(*pixel, tile[y.rem_euclid(11) as usize * 17 + (x + 14) % 17]);
            }
        }
    }

    #[test]
    fn normals_follow_height_across_both_tile_boundaries() {
        let p = pattern();
        for origin in [[-1, 12433], [9247, -1]] {
            let mut patch = [Texel::default(); 9];
            p.render_region([32768; 2], origin, [3, 3], &mut patch, || false).unwrap();
            let [x, y, z] = patch[4].normal;
            for (slope, before, after) in [(x, 3usize, 5usize), (y, 1, 7)] {
                let derivative = (patch[after].height - patch[before].height) * 16384.0;
                assert!((slope / z + p.relief * derivative).abs() < 0.002);
            }
        }
    }

    #[test]
    fn transparent_paint_and_unit_normals_are_repeatable_and_seeded() {
        let mut p = pattern();
        let render = |p: &Pattern| {
            let mut pixels = vec![Texel::default(); 64 * 64];
            p.render_region([64; 2], [0; 2], [64; 2], &mut pixels, || false).unwrap();
            pixels
        };
        let pixels = render(&p);
        assert_eq!(pixels, render(&p));
        assert!(pixels.iter().any(|t| t.linear_srgba == p.low_linear_srgba));
        assert!(pixels.iter().any(|t| t.linear_srgba == p.high_linear_srgba));
        assert!(pixels.iter().any(|t| t.normal[2] < 0.99));
        for t in &pixels {
            assert!((0.0..=1.0).contains(&t.height));
            assert!(t.linear_srgba.iter().all(|v| (0.0..=1.0).contains(v)));
            assert!((t.normal.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() < 1e-6);
        }
        p.seed += 1;
        assert_ne!(pixels, render(&p));
        p.relief = 0.0;
        assert!(render(&p).iter().all(|t| t.normal == [0.0, 0.0, 1.0]));
    }

    #[test]
    fn invalid_inputs_leave_the_buffer_untouched() {
        let mut p = pattern();
        let mut out = [Texel::default()];
        for size in [[0, 1], [2, 1], [u32::MAX; 2]] {
            assert!(p.render_region([1; 2], [0; 2], size, &mut out, || false).is_err());
        }
        for period in [[0, 1], [1, 65537]] {
            assert!(p.render_row(period, [0; 2], &mut out, || false).is_err());
        }
        for value in [f32::NAN, f32::INFINITY, -0.1, 1.1] {
            p.high_linear_srgba[3] = value;
            assert!(p.render_row([1; 2], [0; 2], &mut out, || false).is_err());
        }
        p = pattern();
        p.cells = [257, 1];
        assert!(p.validate().is_err());
        p.cells = [1, 1];
        p.feather = 0.0;
        assert!(p.validate().is_err());
        assert_eq!(out, [Texel::default()]);
    }

    #[test]
    fn cancellation_stops_inside_a_long_row() {
        let mut out = [Texel::default(); 130];
        let mut polls = 0;
        let result = pattern().render_row([1, 1], [i32::MAX, i32::MIN], &mut out, || {
            polls += 1;
            polls == 2
        });
        assert_eq!(result, Err("Pattern generation cancelled."));
        assert_ne!(out[63], Texel::default());
        assert_eq!(out[64], Texel::default());
    }
}
