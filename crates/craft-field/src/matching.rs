//! Fit global, editable target RGB curves from independent straight sRGB SDR samples.
//! The host selects distinct sources, converts both to the same encoded space,
//! and applies the result only to the target. Masks select analysis pixels only.
//! There is no profile conversion, pixel pairing, hue rotation or temporal tracking.
//! The host must exclude HDR and show a preview for unrelated or mixed content.
//!
//! The 10th, 30th, 50th, 70th and 90th percentiles vote on each control's offset,
//! weighted by proximity in the target. Black and white stay fixed. Before scaling
//! by strength, offsets move at most 12 codes per interval and 48 from identity.
//! Hosts interpolate the controls themselves and can differ between knots.

use crate::adjust::{Curves, Point};
use serde::{Deserialize, Serialize};

const MAX_PIXELS: usize = 64 * 1024 * 1024;
const FULL: u64 = 255 * 255;
const CANCELLED: &str = "Colour matching cancelled.";
type Levels = [u8; 5];

/// Strength zero preserves identity. One requests the full bounded adjustment.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Transfer {
    pub strength: f32,
}

impl Default for Transfer {
    fn default() -> Self {
        Self { strength: 1.0 }
    }
}

/// Tightly packed straight sRGB RGBA8, up to 64 Mi pixels.
/// Optional coverage has one byte per pixel, zero outside the analysis crop.
#[derive(Clone, Copy)]
pub struct Shot<'a> {
    pub width: u32,
    pub height: u32,
    pub rgba: &'a [u8],
    pub mask: Option<&'a [u8]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Estimate {
    pub curves: Curves,
    /// Weakest sample support and channel spread in either shot, in [0,1].
    /// This cannot establish scene correspondence or aesthetic suitability.
    pub confidence: f32,
}

impl Transfer {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !(0.0..=1.0).contains(&self.strength) {
            return Err("Match strength must be between zero and one.");
        }
        Ok(())
    }

    /// Each shot needs at least 32 opaque pixel equivalents. Each RGB channel
    /// needs four distinct sampled quantiles and a 10–90% span of at least 16.
    /// Work is linear in pixels with fixed histogram storage.
    pub fn estimate(&self, reference: Shot<'_>, target: Shot<'_>, mut cancelled: impl FnMut() -> bool) -> Result<Estimate, &'static str> {
        self.validate()?;
        reference.validate()?;
        target.validate()?;
        let (to, a) = reference.distribution(&mut cancelled)?;
        let (from, b) = target.distribution(&mut cancelled)?;
        let mut curves = Curves::default();
        for ((row, source), destination) in [&mut curves.red, &mut curves.green, &mut curves.blue].into_iter().zip(from).zip(to) {
            *row = controls(source, destination, self.strength);
        }
        curves.validate()?;
        if cancelled() {
            return Err(CANCELLED);
        }
        Ok(Estimate { curves, confidence: a.min(b) })
    }
}

impl Shot<'_> {
    fn validate(&self) -> Result<(), &'static str> {
        let count = (self.width as usize)
            .checked_mul(self.height as usize)
            .filter(|n| (1..=MAX_PIXELS).contains(n))
            .ok_or("Invalid match image dimensions.")?;
        if self.rgba.len() != count * 4 || self.mask.is_some_and(|m| m.len() != count) {
            return Err("Match image or mask length disagrees with its dimensions.");
        }
        Ok(())
    }

    fn distribution(&self, cancelled: &mut impl FnMut() -> bool) -> Result<([Levels; 3], f32), &'static str> {
        let mut hist = [[0_u64; 256]; 3];
        let mut total = 0;
        for (i, pixel) in self.rgba.as_chunks::<4>().0.iter().enumerate() {
            if i.is_multiple_of(4096) && cancelled() {
                return Err(CANCELLED);
            }
            let weight = u64::from(pixel[3]) * u64::from(self.mask.map_or(255, |m| m[i]));
            total += weight;
            for (bins, &value) in hist.iter_mut().zip(pixel) {
                bins[usize::from(value)] += weight;
            }
        }
        if total < 32 * FULL {
            return Err("Select more visible pixels for colour matching.");
        }
        let mut support = (total as f32 / (256 * FULL) as f32).min(1.0);
        let mut levels = [[0; 5]; 3];
        for (bins, row) in hist.iter_mut().zip(&mut levels) {
            let mut sum = 0;
            for bin in bins.iter_mut() {
                sum += *bin;
                *bin = sum;
            }
            *row = [1_u64, 3, 5, 7, 9].map(|rank| bins.partition_point(|&v| v * 10 < rank * total) as u8);
            let span = row[4] - row[0];
            if span < 16 || row.windows(2).filter(|w| w[0] < w[1]).count() < 3 {
                return Err("Select a broader range of tones in each RGB channel.");
            }
            support = support.min(f32::from(span) / 96.0);
        }
        Ok((levels, support))
    }
}

fn controls(from: Levels, to: Levels, strength: f32) -> Vec<Point> {
    let mut points = vec![[0, 0]];
    let mut previous = 0;
    for x in (32_i32..255).step_by(32) {
        let mut sum = 0.0;
        let mut weight = 0.0;
        for (a, b) in from.into_iter().zip(to) {
            let distance = (x - i32::from(a)) as f32 / 32.0;
            let w = 1.0 / (1.0 + distance * distance);
            sum += w * (f32::from(b) - f32::from(a));
            weight += w;
        }
        let limit = 48.min((256 - x) / 32 * 12);
        let desired = (sum / weight).clamp(-48.0, 48.0).round() as i32;
        let shift = desired.clamp(previous - 12, previous + 12).clamp(-limit, limit);
        let y = x + (strength * shift as f32).round() as i32;
        points.push([x as u8, y as u8]);
        previous = shift;
    }
    if points.iter().all(|p| p[0] == p[1]) {
        points.truncate(1);
    }
    points.push([255, 255]);
    points
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adjust::Channel;

    fn shot(rgba: &[u8]) -> Shot<'_> {
        Shot { width: (rgba.len() / 4) as u32, height: 1, rgba, mask: None }
    }

    fn ramp() -> Vec<u8> {
        (64..192).flat_map(|v| [v, v, v, 255]).collect()
    }

    #[test]
    fn settings_require_one_known_strength() {
        use serde::de::value::{Error, MapDeserializer};
        let read = |fields: Vec<(&'static str, f32)>| Transfer::deserialize(MapDeserializer::<_, Error>::new(fields.into_iter()));
        assert!(read(vec![("strength", 0.5)]).is_ok());
        assert!(read(vec![]).is_err());
        assert!(read(vec![("strength", 0.5), ("strength", 1.0)]).is_err());
        assert!(read(vec![("strength", 0.5), ("extra", 1.0)]).is_err());
    }

    #[test]
    fn matches_reordered_different_size_shots_and_leaves_editable_controls() {
        let pixels = ramp();
        let reference: Vec<_> = (64..192).rev().flat_map(|v| [v + 24, v, v - 16, 255]).collect();
        let doubled = reference.repeat(2);
        let from = shot(&pixels);
        let to = Shot { width: 16, height: 16, ..shot(&doubled) };
        let fit = |strength| Transfer { strength }.estimate(to, from, || false).unwrap().curves;
        assert_eq!(fit(0.0), Curves::default());
        let mut full = fit(1.0);
        let half = fit(0.5).photo_lut().unwrap();
        let lut = full.photo_lut().unwrap();
        for i in 80..176 {
            let original = i as f32 / 255.0;
            assert!(original < half[0][i] && half[0][i] < lut[0][i]);
            assert!(original > half[2][i] && half[2][i] > lut[2][i]);
            assert!((lut[1][i] - original).abs() < 0.001);
            assert!((lut[0][i] * 255.0 - i as f32 - 24.0).abs() < 3.0);
        }
        full.insert(Channel::Red, [17, 19]).unwrap();
        full.validate().unwrap();
    }

    #[test]
    fn hidden_pixels_and_cropped_regions_have_no_vote() {
        let pixels = ramp();
        let mut extended = pixels.clone();
        extended.extend([255, 0, 0, 0].repeat(256));
        extended.extend([0, 255, 0, 255].repeat(256));
        let mut mask = vec![255; 384];
        mask.resize(640, 0);
        let cropped = Shot { mask: Some(&mask), ..shot(&extended) };
        for (a, b) in [(cropped, shot(&pixels)), (shot(&pixels), cropped)] {
            let result = Transfer::default().estimate(a, b, || false).unwrap();
            assert_eq!(result.curves, Curves::default());
            assert!((0.0..=1.0).contains(&result.confidence));
        }
    }

    #[test]
    fn partial_alpha_and_coverage_multiply_and_reduce_confidence() {
        let pixels = ramp();
        let mut faded = pixels.clone();
        for p in faded.as_chunks_mut::<4>().0 {
            p[3] = 128;
        }
        let fit = |s| Transfer::default().estimate(shot(&pixels), s, || false);
        let clear = fit(shot(&pixels)).unwrap();
        let soft = fit(Shot { mask: Some(&[128; 128]), ..shot(&faded) }).unwrap();
        assert!(soft.confidence > 0.0 && soft.confidence < clear.confidence);
        assert!(fit(Shot { mask: Some(&[96; 128]), ..shot(&faded) }).is_err());
    }

    #[test]
    fn rejects_bad_buffers_settings_and_weak_channels() {
        let pixels = ramp();
        let good = shot(&pixels);
        for strength in [-0.1, 1.1, f32::NAN, f32::INFINITY] {
            assert!(Transfer { strength }.estimate(good, good, || false).is_err());
        }
        let flat: Vec<_> = (64..192).flat_map(|v| [v, 80, v, 255]).collect();
        let binary = [0, 0, 0, 255, 255, 255, 255, 255].repeat(64);
        let narrow: Vec<_> = (0..128).flat_map(|v| [v % 8, v, v, 255]).collect();
        for bad in [
            shot(&[]),
            shot(&pixels[..127]),
            shot(&flat),
            shot(&binary),
            shot(&narrow),
            Shot { width: u32::MAX, height: u32::MAX, ..good },
            Shot { mask: Some(&[0; 127]), ..good },
            Shot { mask: Some(&[0; 128]), ..good },
        ] {
            assert!(Transfer::default().estimate(bad, good, || false).is_err());
            assert!(Transfer::default().estimate(good, bad, || false).is_err());
        }
    }

    #[test]
    fn extreme_contrast_and_outliers_keep_the_sampled_curve_increasing() {
        let pixels = ramp();
        let mut high: Vec<_> = (0..128).flat_map(|v| [v * 2, v + 120, v, 255]).collect();
        high.extend([255, 0, 255, 255].repeat(3));
        for (a, b) in [(shot(&pixels), shot(&high)), (shot(&high), shot(&pixels))] {
            let curves = Transfer::default().estimate(a, b, || false).unwrap().curves;
            for channel in Channel::ALL {
                let row = curves.points(channel);
                assert!(row.windows(2).all(|w| w[0][1] < w[1][1]));
                assert!(row.iter().all(|p| p[0].abs_diff(p[1]) <= 48));
                assert!(curves.photo_samples(channel).unwrap().windows(2).all(|w| w[0] <= w[1]));
            }
        }
    }

    #[test]
    fn cancellation_during_either_scan_or_before_delivery_discards_the_fit() {
        let pixels = ramp().repeat(64);
        let input = shot(&pixels);
        for stop in [1, 2, 4, 5] {
            let mut polls = 0;
            let result = Transfer::default().estimate(input, input, || {
                polls += 1;
                polls >= stop
            });
            assert_eq!(result, Err(CANCELLED));
        }
    }
}
