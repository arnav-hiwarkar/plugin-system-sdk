//! Pointwise coverage for a host-owned mask or selection transaction.
//! Input pixels are straight RGBA. Discard all staged output on any error.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Luminance,
    Alpha,
    Selection,
    ExistingMask,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    ReplaceMask,
    AddMask,
    SubtractMask,
    IntersectMask,
    /// Replace only the document selection with the generated coverage.
    LoadSelection,
    CreateChannel,
}

/// The host resolves this from the actual pixel encoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    Srgb,
    DisplayP3,
    LinearSrgb,
    LinearDisplayP3,
}

impl Profile {
    fn luminance(self, [r, g, b]: [f32; 3]) -> Result<f32, &'static str> {
        let encoded = matches!(self, Self::Srgb | Self::DisplayP3);
        let decode = |v: f32| {
            if !v.is_finite() || (encoded && !(0.0..=1.0).contains(&v)) {
                return Err("Invalid RGB sample for the matte profile.");
            }
            Ok(if !encoded {
                v
            } else if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            })
        };
        // Match optics::Primaries. Accumulate in f64 for extended linear samples.
        let weights: [f64; 3] = match self {
            Self::Srgb | Self::LinearSrgb => [0.2126, 0.7152, 0.0722],
            Self::DisplayP3 | Self::LinearDisplayP3 => [0.2289746, 0.6917385, 0.0792869],
        };
        let y = weights[0] * f64::from(decode(r)?) + weights[1] * f64::from(decode(g)?) + weights[2] * f64::from(decode(b)?);
        Ok(y.clamp(0.0, 1.0) as f32)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Matte {
    pub source: Source,
    /// Inclusive plateau with smooth edges outside it. None passes the source through.
    pub range: Option<[f32; 2]>,
    pub falloff: f32,
    pub invert: bool,
    /// Limit the edit to the current selection, preserving the destination outside.
    pub limit_to_selection: bool,
    pub operation: Operation,
}

impl Default for Matte {
    fn default() -> Self {
        Self { source: Source::Luminance, range: None, falloff: 0.0, invert: false, limit_to_selection: false, operation: Operation::ReplaceMask }
    }
}

/// Aligned samples from one host span. Supply only the planes needed by the recipe.
#[derive(Clone, Copy, Debug)]
pub struct Span<'a> {
    pub profile: Profile,
    pub rgba: &'a [[f32; 4]],
    pub selection: Option<&'a [f32]>,
    pub mask: Option<&'a [f32]>,
}

fn unit(v: f32) -> Result<f32, &'static str> {
    if (0.0..=1.0).contains(&v) { Ok(v) } else { Err("Expected finite coverage in 0..=1.") }
}

impl Matte {
    pub const MAX_SPAN: usize = 65536;

    pub fn validate(self) -> Result<(), &'static str> {
        unit(self.falloff)?;
        if let Some([lo, hi]) = self.range {
            unit(lo)?;
            unit(hi)?;
            if lo > hi {
                return Err("Matte range must be ordered.");
            }
        } else if self.falloff != 0.0 {
            return Err("Falloff requires a matte range.");
        }
        Ok(())
    }

    fn shape(self, value: f32) -> f32 {
        let weight = if let Some([lo, hi]) = self.range {
            let distance = (lo - value).max(value - hi);
            if distance <= 0.0 {
                1.0
            } else if distance >= self.falloff {
                0.0
            } else {
                let t = 1.0 - distance / self.falloff;
                t * t * (3.0 - 2.0 * t)
            }
        } else {
            value
        };
        if self.invert { 1.0 - weight } else { weight }
    }

    /// Writes a nonempty span into caller scratch. Polls before every 256 samples
    /// and after the last sample. The caller owns the frame budget and rollback.
    pub fn process(self, input: Span<'_>, output: &mut [f32], mut cancelled: impl FnMut() -> bool) -> Result<(), &'static str> {
        self.validate()?;
        let n = output.len();
        if !(1..=Self::MAX_SPAN).contains(&n)
            || ((!input.rgba.is_empty() || matches!(self.source, Source::Luminance | Source::Alpha)) && input.rgba.len() != n)
            || input.selection.is_some_and(|p| p.len() != n)
            || input.mask.is_some_and(|p| p.len() != n)
        {
            return Err("Invalid matte span length.");
        }
        let combine = matches!(self.operation, Operation::AddMask | Operation::SubtractMask | Operation::IntersectMask);
        if (combine
            || self.source == Source::ExistingMask
            || (self.limit_to_selection && !matches!(self.operation, Operation::LoadSelection | Operation::CreateChannel)))
            && input.mask.is_none()
        {
            return Err("This operation requires an existing mask.");
        }
        if (self.source == Source::Selection || self.limit_to_selection) && input.selection.is_none() {
            return Err("This operation requires a selection.");
        }
        for (i, dst) in output.iter_mut().enumerate() {
            if i % 256 == 0 && cancelled() {
                return Err("Matte cancelled.");
            }
            let mask = unit(input.mask.map_or(0.0, |p| p[i]))?;
            let selection = unit(input.selection.map_or(0.0, |p| p[i]))?;
            let generated = match self.source {
                Source::Luminance => {
                    let [r, g, b, a] = input.rgba[i];
                    let alpha = unit(a)?;
                    if alpha == 0.0 { 0.0 } else { alpha * self.shape(input.profile.luminance([r, g, b])?) }
                }
                Source::Alpha => self.shape(unit(input.rgba[i][3])?),
                Source::Selection => self.shape(selection),
                Source::ExistingMask => self.shape(mask),
            };
            let result = match self.operation {
                Operation::ReplaceMask | Operation::LoadSelection | Operation::CreateChannel => generated,
                Operation::AddMask => mask.max(generated),
                Operation::SubtractMask => (mask - generated).max(0.0),
                Operation::IntersectMask => mask.min(generated),
            };
            let old = match self.operation {
                Operation::LoadSelection => selection,
                Operation::CreateChannel => 0.,
                _ => mask,
            };
            *dst = if !self.limit_to_selection || selection == 1.0 { result } else { old + selection * (result - old) };
        }
        if cancelled() {
            return Err("Matte cancelled.");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_channel_limits_coverage_without_reading_an_old_mask() {
        let mut out = [1.; 3];
        let input = Span { selection: Some(&[0., 0.5, 1.]), ..pixels(&[[1.; 4]; 3]) };
        Matte { source: Source::Alpha, operation: Operation::CreateChannel, limit_to_selection: true, ..Matte::default() }
            .process(input, &mut out, || false)
            .unwrap();
        assert_eq!(out, [0., 0.5, 1.]);
    }

    fn pixels(rgba: &[[f32; 4]]) -> Span<'_> {
        Span { profile: Profile::Srgb, rgba, selection: None, mask: None }
    }

    #[test]
    fn luminance_uses_transfer_and_primaries() {
        let mut span = pixels(&[[1., 0., 0., 1.], [0.5, 0.5, 0.5, 1.], [1., 1., 1., 0.25]]);
        for (profile, red, gray) in [
            (Profile::Srgb, 0.2126, 0.21404114),
            (Profile::DisplayP3, 0.2289746, 0.21404114),
            (Profile::LinearSrgb, 0.2126, 0.5),
            (Profile::LinearDisplayP3, 0.2289746, 0.5),
        ] {
            span.profile = profile;
            let mut out = [0.; 3];
            Matte::default().process(span, &mut out, || false).unwrap();
            assert!((out[0] - red).abs() < 1e-6 && (out[1] - gray).abs() < 1e-6);
            assert_eq!(out[2], 0.25);
        }
    }

    #[test]
    fn inversion_cannot_reveal_hidden_rgb() {
        let span = pixels(&[[f32::NAN, 1., 0., 0.], [0., 0., 0., 0.5]]);
        let mut out = [0.; 2];
        let mut recipe = Matte { invert: true, ..Matte::default() };
        recipe.process(span, &mut out, || false).unwrap();
        assert_eq!(out, [0., 0.5]);
        recipe.source = Source::Alpha;
        recipe.process(span, &mut out, || false).unwrap();
        assert_eq!(out, [1., 0.5]);
    }

    #[test]
    fn inclusive_band_and_soft_shoulders() {
        let span = Span { selection: Some(&[0., 0.125, 0.25, 0.75, 0.875, 1.]), ..pixels(&[]) };
        let mut recipe = Matte { source: Source::Selection, range: Some([0.25, 0.75]), falloff: 0.25, ..Matte::default() };
        let mut out = [0.; 6];
        recipe.process(span, &mut out, || false).unwrap();
        assert_eq!(out, [0., 0.5, 1., 1., 0.5, 0.]);
        recipe.falloff = 0.;
        recipe.process(span, &mut out, || false).unwrap();
        assert_eq!(out, [0., 0., 1., 1., 0., 0.]);
    }

    #[test]
    fn distinct_destinations_and_soft_selection() {
        let span = Span { selection: Some(&[0., 0.5, 1.]), mask: Some(&[0.75; 3]), ..pixels(&[]) };
        let mut out = [0.; 3];
        for (operation, expected) in [
            (Operation::ReplaceMask, [0., 0.5, 1.]),
            (Operation::AddMask, [0.75, 0.75, 1.]),
            (Operation::SubtractMask, [0.75, 0.25, 0.]),
            (Operation::IntersectMask, [0., 0.5, 0.75]),
        ] {
            Matte { source: Source::Selection, operation, ..Matte::default() }.process(span, &mut out, || false).unwrap();
            assert_eq!(out, expected);
        }
        Matte { source: Source::ExistingMask, operation: Operation::LoadSelection, ..Matte::default() }.process(span, &mut out, || false).unwrap();
        assert_eq!(out, [0.75; 3]);
        Matte { source: Source::ExistingMask, invert: true, limit_to_selection: true, ..Matte::default() }.process(span, &mut out, || false).unwrap();
        assert_eq!(out, [0.75, 0.5, 0.25]);
    }

    #[test]
    fn reject_invalid_data_and_incomplete_inputs() {
        let recipe = Matte::default();
        for range in [[0.8, 0.1], [f32::NAN, 1.], [0., 1.1]] {
            assert!(Matte { range: Some(range), ..recipe }.validate().is_err());
        }
        assert!(Matte { falloff: 0.1, ..recipe }.validate().is_err());
        assert!(recipe.process(pixels(&[]), &mut [0.], || false).is_err());
        assert!(recipe.process(pixels(&[[f32::INFINITY; 4]]), &mut [0.], || false).is_err());
        assert!(Matte { operation: Operation::AddMask, ..recipe }.process(pixels(&[[0.; 4]]), &mut [0.], || false).is_err());
        assert!(Matte { source: Source::Selection, ..recipe }.process(pixels(&[]), &mut [0.], || false).is_err());
    }

    #[test]
    fn cancel_between_blocks() {
        let mut out = [-1.; 257];
        let mut polls = 0;
        assert!(
            Matte::default()
                .process(pixels(&[[1.; 4]; 257]), &mut out, || {
                    polls += 1;
                    polls == 2
                })
                .is_err()
        );
        assert_eq!(out[255], 1.);
        assert_eq!(out[256], -1.);
    }
}
