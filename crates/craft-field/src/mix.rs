//! Two host-approved, aligned planes in a common linear premultiplied RGBA space.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mix {
    pub mode: Mode,
    pub strength: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    SourceOver,
    Multiply,
    Screen,
    Overlay,
    Difference,
    Darken,
    Lighten,
    Add,
}

/// Half-open document coordinates. Host metadata, never selected by the recipe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    pub origin: [i32; 2],
    pub size: [u32; 2],
}

impl Bounds {
    /// Work in pixel pairs, also the required length of every supplied slice.
    pub fn pixels(self) -> Result<usize, &'static str> {
        for (start, extent) in self.origin.into_iter().zip(self.size) {
            if !(1..=65_536).contains(&extent) || start.checked_add_unsigned(extent).is_none() {
                return Err("Invalid mix extent or placement.");
            }
        }
        let [w, h] = self.size;
        let count = u64::from(w) * u64::from(h);
        if count > 16_777_216 {
            return Err("Mix exceeds the pixel budget.");
        }
        Ok(count as usize)
    }
}

/// Packed, top-down rows with no padding. Mask samples are linear coverage.
#[derive(Clone, Copy, Debug)]
pub struct Plane<'a, T> {
    pub bounds: Bounds,
    pub samples: &'a [T],
}

impl<T> Plane<'_, T> {
    fn matches(&self, bounds: Bounds, count: usize) -> bool {
        self.bounds == bounds && self.samples.len() == count
    }
}

impl Mix {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !(0.0..=1.0).contains(&self.strength) {
            return Err("Mix strength must be between zero and one.");
        }
        Ok(())
    }

    /// Output covers exactly the approved bounds. Discard all scratch on any error.
    pub fn process(
        &self,
        approved: Bounds,
        backdrop: Plane<'_, [f32; 4]>,
        source: Plane<'_, [f32; 4]>,
        mask: Option<Plane<'_, f32>>,
        scratch: &mut [[f32; 4]],
        mut cancelled: impl FnMut() -> bool,
    ) -> Result<(), &'static str> {
        self.validate()?;
        let count = approved.pixels()?;
        if scratch.len() != count
            || !backdrop.matches(approved, count)
            || !source.matches(approved, count)
            || mask.is_some_and(|m| !m.matches(approved, count))
        {
            return Err("Mix requires aligned planes of the approved size.");
        }
        let mut check = || {
            if cancelled() { Err("Mix cancelled.") } else { Ok(()) }
        };
        for (i, dst) in scratch.iter_mut().enumerate() {
            if i % 256 == 0 {
                check()?;
            }
            let b = backdrop.samples[i];
            let s = source.samples[i];
            let coverage = mask.map_or(1.0, |m| m.samples[i]);
            if !valid(b) || !valid(s) || !(0.0..=1.0).contains(&coverage) {
                return Err("Mix requires finite RGB and unit-range alpha and coverage.");
            }
            let weight = f64::from(self.strength) * f64::from(coverage);
            *dst = self.composite(b, s, weight);
            if !valid(*dst) {
                return Err("Mix result exceeds the finite RGBA range.");
            }
        }
        check()
    }

    fn composite(&self, b: [f32; 4], s: [f32; 4], weight: f64) -> [f32; 4] {
        if weight == 0.0 {
            return b;
        }
        let ba = f64::from(b[3]);
        let sa = f64::from(s[3]) * weight;
        let mut out = [0.0; 4];
        out[3] = (sa + ba * (1.0 - sa)) as f32;
        for c in 0..3 {
            let x = f64::from(b[c]);
            let y = f64::from(s[c]) * weight;
            // No covered intersection at zero alpha. Keep radiance even there.
            let value = if ba == 0.0 || sa == 0.0 || self.mode == Mode::SourceOver {
                x * (1.0 - sa) + y
            } else {
                // Intersection terms are already multiplied by both alphas.
                let bx = x * sa;
                let sy = y * ba;
                let overlap = match self.mode {
                    Mode::SourceOver => sy,
                    Mode::Multiply => x * y,
                    // Factor the larger term so white screens even extreme HDR to white.
                    Mode::Screen if bx.abs() > sy.abs() => x * (sa - y) + sy,
                    Mode::Screen => y * (ba - x) + bx,
                    Mode::Overlay if 2.0 * x <= ba => 2.0 * x * y,
                    Mode::Overlay => ba * sa - 2.0 * (ba - x) * (sa - y),
                    Mode::Difference => (bx - sy).abs(),
                    Mode::Darken => bx.min(sy),
                    Mode::Lighten => bx.max(sy),
                    Mode::Add => bx + sy,
                };
                x * (1.0 - sa) + y * (1.0 - ba) + overlap
            };
            out[c] = value as f32;
        }
        out
    }
}

fn valid(pixel: [f32; 4]) -> bool {
    (0.0..=1.0).contains(&pixel[3]) && pixel[..3].iter().all(|v| v.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: Bounds = Bounds { origin: [-2, 5], size: [1, 1] };
    const FULL: Mix = Mix { mode: Mode::SourceOver, strength: 1.0 };

    fn plane<T>(samples: &[T]) -> Plane<'_, T> {
        Plane { bounds: ONE, samples }
    }

    fn render(mix: Mix, b: [f32; 4], s: [f32; 4], mask: f32) -> Result<[f32; 4], &'static str> {
        let mut out = [[0.0; 4]];
        mix.process(ONE, plane(&[b]), plane(&[s]), Some(plane(&[mask])), &mut out, || false)?;
        Ok(out[0])
    }

    #[test]
    fn half_covered_inputs_blend_only_in_the_intersection() {
        // Straight backdrop .25 and source .75. Unshared contribution is .25.
        for (mode, overlap) in [
            (Mode::SourceOver, 0.75),
            (Mode::Multiply, 0.1875),
            (Mode::Screen, 0.8125),
            (Mode::Overlay, 0.375),
            (Mode::Difference, 0.5),
            (Mode::Darken, 0.25),
            (Mode::Lighten, 0.75),
            (Mode::Add, 1.0),
        ] {
            let pixel = render(Mix { mode, ..FULL }, [0.125, 0.375, 0.0, 0.5], [0.375, 0.125, 0.0, 0.5], 1.0).unwrap();
            assert_eq!(pixel[0], 0.25 + 0.25 * overlap, "{mode:?}");
            assert_eq!(pixel[3], 0.75);
            if mode == Mode::Overlay {
                assert_eq!(pixel[1], 0.25 + 0.25 * 0.625);
            }
        }
    }

    #[test]
    fn strength_and_mask_scale_source_once_including_alpha() {
        let mix = Mix { strength: 0.5, ..FULL };
        let b = [-2.0, 4.0, 1.0, 0.5];
        let s = [2.0, -1.0, 0.0, 0.5];
        assert_eq!(render(mix, b, s, 0.5).unwrap(), [-1.25, 3.25, 0.875, 0.5625]);
        assert_eq!(render(mix, b, s, 0.0).unwrap(), b);
    }

    #[test]
    fn zero_alpha_emits_but_never_creates_coverage() {
        let mix = Mix { mode: Mode::Multiply, ..FULL };
        let light = [4.0, -2.0, 0.0, 0.0];
        let paint = [0.5, 0.0, 0.25, 0.5];
        assert_eq!(render(mix, paint, light, 0.5).unwrap(), [2.5, -1.0, 0.25, 0.5]);
        assert_eq!(render(mix, light, paint, 1.0).unwrap(), [2.5, -1.0, 0.25, 0.5]);
        assert_eq!(render(mix, light, light, 1.0).unwrap(), [8.0, -4.0, 0.0, 0.0]);
    }

    #[test]
    fn reject_invalid_samples_even_under_zero_mask_and_reject_overflow() {
        for v in [-0.01, 1.01, f32::NAN, f32::INFINITY] {
            assert!(Mix { strength: v, ..FULL }.validate().is_err());
            assert!(render(FULL, [0.0; 4], [0.0, 0.0, 0.0, v], 0.0).is_err());
            assert!(render(FULL, [0.0; 4], [0.0; 4], v).is_err());
        }
        assert!(render(FULL, [f32::NAN, 0.0, 0.0, 1.0], [0.0; 4], 1.0).is_err());
        let hot = [f32::MAX, 0.0, 0.0, 1.0];
        assert!(render(Mix { mode: Mode::Multiply, ..FULL }, hot, hot, 1.0).is_err());
    }

    #[test]
    fn white_screens_extreme_hdr_to_white() {
        let mix = Mix { mode: Mode::Screen, ..FULL };
        let hot = [f32::MAX, -f32::MAX, 0.0, 1.0];
        assert_eq!(render(mix, hot, [1.0; 4], 1.0).unwrap(), [1.0; 4]);
        assert_eq!(render(mix, [1.0; 4], hot, 1.0).unwrap(), [1.0; 4]);
    }

    #[test]
    fn reject_bad_extents_and_equal_length_at_wrong_location() {
        for size in [[0, 1], [1, 65537], [65536, 65536]] {
            assert!(Bounds { size, ..ONE }.pixels().is_err());
        }
        let shifted = Bounds { origin: [0, 0], ..ONE };
        assert!(Bounds { origin: [i32::MAX, 0], ..ONE }.pixels().is_err());
        let p = plane(&[[0.0; 4]]);
        let mut out = [[1.0; 4]];
        assert!(FULL.process(ONE, p, Plane { bounds: shifted, ..p }, None, &mut out, || false).is_err());
        assert!(FULL.process(ONE, p, p, Some(plane(&[])), &mut out, || false).is_err());
        assert_eq!(out, [[1.0; 4]]);
    }

    #[test]
    fn cancel_between_blocks_and_before_publication() {
        for width in [256, 257] {
            let bounds = Bounds { size: [width, 1], ..ONE };
            let p = Plane { bounds, samples: &[[0.0; 4]; 257][..width as usize] };
            let mut out = [[1.0; 4]; 257];
            let mut calls = 0;
            assert!(
                FULL.process(bounds, p, p, None, &mut out[..width as usize], || {
                    calls += 1;
                    calls == 2
                })
                .is_err()
            );
            assert_eq!(out[255], [0.0; 4]);
            assert_eq!(out[256], [1.0; 4]);
        }
    }
}
