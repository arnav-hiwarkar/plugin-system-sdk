use crate::{Offer, Settings};
use craft_brush_pack::{MAX_MASK_PIXELS, MAX_MASK_SIDE};
use craft_field::{Field, FieldInfo};

/// Data-only cost model for a Portrait program at its reviewed defaults.
#[derive(Clone, Copy, Debug)]
pub struct PortraitBudget {
    field: Option<FieldInfo>,
    neutral: bool,
}

/// Selection bounds are measured before paint. Sparse masks do not reduce the area charged.
#[derive(Clone, Copy, Debug)]
pub struct SelectionFit {
    pub requested: [u32; 2],
    pub suggested: [u32; 2],
    pub max_pixels: usize,
    pub field_work: u128,
    pub gpu: Result<(), &'static str>,
}

impl Offer {
    pub fn portrait_budget(&self) -> Option<PortraitBudget> {
        let Settings::Portrait { detail_gain, tone_gain, .. } = self.settings else {
            return None;
        };
        Some(PortraitBudget { field: self.field, neutral: detail_gain == 1.0 && tone_gain == 1.0 })
    }
}

impl PortraitBudget {
    /// Evaluate dimensions without allocating pixels, sampling the target or opening a device.
    pub fn estimate(self, requested: [u32; 2]) -> Result<SelectionFit, &'static str> {
        if requested.iter().any(|&n| n < 2) {
            return Err("Both selection dimensions must be at least two pixels.");
        }
        let max_pixels = self.field.map_or(MAX_MASK_PIXELS, |f| f.max_samples.min(MAX_MASK_PIXELS));
        let [w, h] = requested.map(u64::from);
        let area = w * h;
        let longest = w.max(h);
        let scale = |n: u64| [w, h].map(|v| ((v * n + longest / 2) / longest).max(2) as u32);
        let mut hi = longest.min(MAX_MASK_SIDE as u64);
        let mut lo = if hi == longest && area <= max_pixels as u64 { hi } else { 2 };
        while lo < hi {
            let mid = lo + (hi - lo).div_ceil(2);
            let [a, b] = scale(mid);
            if u64::from(a) * u64::from(b) > max_pixels as u64 {
                hi = mid - 1;
            } else {
                lo = mid;
            }
        }
        let suggested = scale(lo);
        let gpu = match self.field {
            _ if suggested != requested => Err("Selection exceeds the program budget."),
            None => Err("The native tone and detail pass uses the CPU."),
            Some(info) if info.reads_mean => Err("Mean and detail samples require the CPU."),
            _ if !self.neutral => Err("Set tone and detail to 1 for GPU eligibility."),
            _ if area > Field::MAX_REFERENCE_PIXELS as u64 => Err("GPU input exceeds 4,194,304 pixels."),
            _ => Ok(()),
        };
        let field_work = u128::from(area) * self.field.map_or(0, |f| f.work_per_sample as u128);
        Ok(SelectionFit { requested, suggested, max_pixels, field_work, gpu })
    }
}

impl SelectionFit {
    pub fn fits(self) -> bool {
        self.requested == self.suggested
    }
}

impl std::fmt::Display for SelectionFit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [w, h] = self.requested;
        let [a, b] = self.suggested;
        if !self.fits() {
            return write!(
                f,
                "{w} × {h} exceeds the selection limit. Try {a} × {b} or smaller. At most {} pixels and {MAX_MASK_SIDE} on each side.",
                self.max_pixels
            );
        }
        write!(f, "{w} × {h} fits · {} field work units · ", self.field_work)?;
        f.write_str(self.gpu.err().unwrap_or("Eligible for optional GPU preview at package defaults."))
    }
}

#[cfg(feature = "author")]
impl crate::recipe::Recipe {
    /// Calculate the selection limits of the exact package without granting permission.
    pub fn portrait_budget(&self) -> Result<PortraitBudget, String> {
        let mut review = crate::Review::default();
        review.import(&self.pack()?)?;
        review.offer_for(crate::Adapter::PhotoSelectionV5)?.portrait_budget().ok_or_else(|| "Choose a Portrait package.".into())
    }
}
