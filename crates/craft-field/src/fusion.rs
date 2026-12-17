//! Three approved, equal-sized planes of straight linear RGBA in one working space.
use serde::{Deserialize, Serialize};

type Pixel = [f32; 4];
type Offset = [i32; 2];

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fusion {
    /// Exposure stops from shortest to longest. Output uses the middle scale.
    pub ev: [f32; 3],
    /// Search radius around each manual offset. Zero disables search.
    pub radius: u8,
    /// Short and long source coordinates relative to each reference pixel.
    pub offsets: [Offset; 2],
    /// Maximum relative mismatch accepted from either donor.
    pub deghost: f32,
}

impl Default for Fusion {
    fn default() -> Self {
        Self {
            ev: [-2.0, 0.0, 2.0],
            radius: 4,
            offsets: [[0; 2]; 2],
            deghost: 0.25,
        }
    }
}

#[derive(Debug)]
pub struct Output {
    pub pixels: Vec<Pixel>,
    pub offsets: [Offset; 2],
    /// Separation of the two best scores discounted for error and coverage.
    /// Zero for manual alignment or inadequate support.
    pub confidence: [f32; 2],
}

fn check(cancelled: &mut impl FnMut() -> bool) -> Result<(), &'static str> {
    if cancelled() {
        Err("Fusion cancelled.")
    } else {
        Ok(())
    }
}

struct Donor<'a> {
    width: usize,
    pixels: &'a [Pixel],
    scale: f64,
}

impl Donor<'_> {
    fn sample(&self, x: usize, y: usize, [dx, dy]: Offset) -> Option<Pixel> {
        let x = x.checked_add_signed(dx as isize)?;
        let y = y.checked_add_signed(dy as isize)?;
        if x >= self.width || y >= self.pixels.len() / self.width {
            return None;
        }
        let p = self.pixels[y * self.width + x];
        (p[3] > 0.0).then_some(p)
    }

    fn error(&self, reference: Pixel, p: Pixel) -> f64 {
        let mut error = 0.0_f64;
        for c in 0..3 {
            let a = f64::from(reference[c]);
            let b = f64::from(p[c]) * self.scale;
            if (a == 1.0 && b >= a) || (p[c] == 1.0 && a >= b) {
                continue;
            }
            error = error.max((a - b).abs() / a.abs().max(b.abs()).max(0.01));
        }
        error
    }

    fn align(
        &self,
        reference: &[Pixel],
        manual: Offset,
        radius: i32,
        cancelled: &mut impl FnMut() -> bool,
    ) -> Result<(Offset, f32), &'static str> {
        if radius == 0 {
            return Ok((manual, 0.0));
        }
        let height = reference.len() / self.width;
        let sx = self.width.div_ceil(64);
        let sy = height.div_ceil(64);
        let mut best = f64::INFINITY;
        let mut second = f64::INFINITY;
        let mut winner = manual;
        let mut coverage = 0.0;
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                check(cancelled)?;
                let offset = [manual[0] + dx, manual[1] + dy];
                let mut total = 0.0;
                let mut support = 0.0;
                let mut loss = 0.0;
                for y in (sy / 2..height).step_by(sy) {
                    for x in (sx / 2..self.width).step_by(sx) {
                        let r = reference[y * self.width + x];
                        if r[3] == 0.0 {
                            continue;
                        }
                        total += f64::from(r[3]);
                        if let Some(p) = self.sample(x, y, offset) {
                            let weight = f64::from(r[3].min(p[3]));
                            support += weight;
                            loss += weight * self.error(r, p).min(0.5);
                        }
                    }
                }
                if support < 8.0 || support < total * 0.5 {
                    continue;
                }
                let score = loss / support;
                if score < best {
                    second = best;
                    best = score;
                    winner = offset;
                    coverage = support / total;
                } else if score < second {
                    second = score;
                }
            }
        }
        if !second.is_finite() {
            return Ok((manual, 0.0));
        }
        let confidence =
            (coverage * (second - best) / (second + 0.005) * (1.0 - 2.0 * best).max(0.0)) as f32;
        Ok((if confidence >= 0.1 { winner } else { manual }, confidence))
    }
}

fn quality(value: f32) -> f64 {
    if value == 1.0 {
        0.0
    } else {
        f64::from(value).abs().clamp(0.01, 0.5)
    }
}

impl Fusion {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !self.ev.iter().all(|v| (-16.0..=16.0).contains(v))
            || self.ev[0] >= self.ev[1]
            || self.ev[1] >= self.ev[2]
            || self.radius > 16
            || self
                .offsets
                .iter()
                .flatten()
                .any(|v| !(-4096..=4096).contains(v))
            || !(0.0..=1.0).contains(&self.deghost)
        {
            return Err("Invalid fusion exposure, search, offset or deghost settings.");
        }
        Ok(())
    }

    /// Only a complete, finite result is returned. Input slices are tightly packed in row-major order.
    pub fn render(
        &self,
        width: usize,
        height: usize,
        layers: [&[Pixel]; 3],
        mut cancelled: impl FnMut() -> bool,
    ) -> Result<Output, &'static str> {
        self.validate()?;
        let count = width
            .checked_mul(height)
            .filter(|n| (1..=16_777_216).contains(n))
            .ok_or("Invalid fusion dimensions.")?;
        if layers.iter().any(|layer| layer.len() != count) {
            return Err("Fusion plane size mismatch.");
        }
        for layer in layers {
            for chunk in layer.chunks(4096) {
                check(&mut cancelled)?;
                if chunk
                    .iter()
                    .any(|p| !p.iter().all(|v| v.is_finite()) || !(0.0..=1.0).contains(&p[3]))
                {
                    return Err("Fusion requires finite RGB and unit-range alpha.");
                }
            }
        }
        let donors = [0, 2].map(|i| Donor {
            width,
            pixels: layers[i],
            scale: (f64::from(self.ev[1]) - f64::from(self.ev[i])).exp2(),
        });
        let mut offsets = self.offsets;
        let mut confidence = [0.0; 2];
        for (i, donor) in donors.iter().enumerate() {
            (offsets[i], confidence[i]) = donor.align(
                layers[1],
                self.offsets[i],
                i32::from(self.radius),
                &mut cancelled,
            )?;
        }
        check(&mut cancelled)?;
        let mut pixels = Vec::new();
        pixels
            .try_reserve_exact(count)
            .map_err(|_| "Cannot allocate fusion output.")?;
        for (i, &r) in layers[1].iter().enumerate() {
            if i.is_multiple_of(4096) {
                check(&mut cancelled)?;
            }
            if r[3] == 0.0 {
                pixels.push(r);
                continue;
            }
            let mut out = r;
            let mut weights = [quality(r[0]), quality(r[1]), quality(r[2])];
            let mut coverage = [0.0_f64; 3];
            let mut sums: [f64; 3] = std::array::from_fn(|c| weights[c] * f64::from(r[c]));
            for (donor, offset) in donors.iter().zip(offsets) {
                let Some(p) = donor.sample(i % width, i / width, offset) else {
                    continue;
                };
                if donor.error(r, p) > f64::from(self.deghost) {
                    continue;
                }
                for c in 0..3 {
                    if r[c] == 1.0 && f64::from(p[c]) * donor.scale < 1.0 {
                        continue;
                    }
                    let weight = quality(p[c]) * f64::from(p[3]);
                    if weight > 0.0 {
                        coverage[c] = coverage[c].max(f64::from(p[3]) / f64::from(r[3]));
                    }
                    weights[c] += weight;
                    sums[c] += weight * f64::from(p[c]) * donor.scale;
                }
            }
            for c in 0..3 {
                if weights[c] > 0.0 {
                    let value = sums[c] / weights[c];
                    out[c] = if r[c] == 1.0 {
                        1.0 + (value - 1.0) * coverage[c].min(1.0)
                    } else {
                        value
                    } as f32;
                    if !out[c].is_finite() {
                        return Err("Fusion exceeds float range.");
                    }
                }
            }
            pixels.push(out);
        }
        check(&mut cancelled)?;
        Ok(Output {
            pixels,
            offsets,
            confidence,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_opposite_translations_and_keeps_flat_manual_guess() {
        let mut middle = [[0.0; 4]; 144];
        let mut short = middle;
        let mut long = middle;
        for y in 1..11 {
            for x in 1..11 {
                let i = y * 12 + x;
                let v = ((x * 17 + y * 29 + x * y * 7) % 47 + 1) as f32 / 256.0;
                middle[i] = [v, v, v, 1.0];
                short[i + 11] = [v / 4.0, v / 4.0, v / 4.0, 1.0];
                long[i - 11] = [v * 4.0, v * 4.0, v * 4.0, 1.0];
            }
        }
        let settings = Fusion {
            radius: 2,
            ..Fusion::default()
        };
        let output = settings
            .render(12, 12, [&short, &middle, &long], || false)
            .unwrap();
        assert_eq!(output.offsets, [[-1, 1], [1, -1]]);
        assert!(output.confidence.iter().all(|&c| c > 0.8));
        assert_eq!(output.pixels.as_slice(), &middle[..]);

        let flat = [[0.0, 0.0, 0.0, 1.0]; 144];
        let manual = Fusion {
            offsets: [[1, 0], [0, -1]],
            ..settings
        };
        let output = manual.render(12, 12, [&flat; 3], || false).unwrap();
        assert_eq!(output.offsets, manual.offsets);
        assert_eq!(output.confidence, [0.0; 2]);
    }

    #[test]
    fn manual_alignment_recovers_highlights_only_where_covered() {
        let r = [1.0, -0.5, 2.0, 0.5];
        let hidden = [-8.0, 4.0, 2.0, 0.0];
        let reference = [r, r, r, hidden, r];
        let short = [
            hidden,
            [0.5, -0.125, 0.5, 0.5],
            [0.5, -0.125, 0.5, 0.25],
            hidden,
            [0.5, -0.125, 0.5, 1.0],
        ];
        let settings = Fusion {
            radius: 0,
            offsets: [[1, 0], [0, 0]],
            ..Fusion::default()
        };
        let out = settings
            .render(5, 1, [&short, &reference, &[hidden; 5]], || false)
            .unwrap();
        assert_eq!(
            out.pixels,
            [[2.0, -0.5, 2.0, 0.5], [1.5, -0.5, 2.0, 0.5], r, hidden, r]
        );
    }

    #[test]
    fn disagreement_rejects_the_whole_donor() {
        let r = [[0.125, 0.125, 0.125, 0.75]];
        let long = [[0.875, 0.5, 0.55, 1.0]];
        let layers: [&[Pixel]; 3] = [&[[0.0; 4]], &r, &long];
        let strict = Fusion::default();
        assert_eq!(strict.render(1, 1, layers, || false).unwrap().pixels, r);
        let loose = Fusion {
            deghost: 0.5,
            ..strict
        };
        let out = loose.render(1, 1, layers, || false).unwrap();
        assert!(out.pixels[0][0] > r[0][0]);
        assert!(out.pixels[0][2] > r[0][2]);
        assert_eq!(out.pixels[0][3], r[0][3]);
    }

    #[test]
    fn refuses_invalid_inputs_and_cancels_during_search() {
        let f = Fusion::default();
        for bad in [
            Fusion { ev: [0.0; 3], ..f },
            Fusion { radius: 17, ..f },
            Fusion {
                offsets: [[i32::MIN, 0]; 2],
                ..f
            },
            Fusion {
                deghost: f32::NAN,
                ..f
            },
        ] {
            assert!(bad.validate().is_err());
        }
        let plane = [[0.0; 4]; 16];
        assert!(f.render(usize::MAX, 2, [&plane; 3], || false).is_err());
        assert!(f.render(4, 3, [&plane; 3], || false).is_err());
        for bad in [[f32::INFINITY, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.1]] {
            assert!(
                f.render(4, 4, [&plane, &plane, &[bad; 16]], || false)
                    .is_err()
            );
        }
        let mut polls = 0;
        assert_eq!(
            f.render(4, 4, [&plane; 3], || {
                polls += 1;
                polls == 6
            })
            .unwrap_err(),
            "Fusion cancelled."
        );
    }
}
