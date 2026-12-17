//! A single approved workflow. The host chooses two distinct channels, an unused
//! output name and one insertion point before handing over any coverage.
use craft_field::adjust::Curves;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Combine {
    Add,
    Subtract,
    Intersect,
    Exclude,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Develop {
    pub blend: Combine,
    pub invert: bool,
    pub adjustments: Vec<Curves>,
}

impl Develop {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !(1..=4).contains(&self.adjustments.len()) {
            return Err("Combine the two channels with one to four curve adjustments.");
        }
        self.adjustments.iter().try_for_each(Curves::validate)
    }

    /// Input polarity has already been resolved by the host. White selects.
    pub fn coverage(&self, first: u8, second: u8) -> u8 {
        let mask = match self.blend {
            Combine::Add => first.max(second),
            Combine::Subtract => first.saturating_sub(second),
            Combine::Intersect => first.min(second),
            Combine::Exclude => first.abs_diff(second),
        };
        if self.invert { 255 - mask } else { mask }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invert_after_combining_fractional_masks() {
        for (blend, expected) in [(Combine::Add, 177), (Combine::Subtract, 0), (Combine::Intersect, 55), (Combine::Exclude, 122)] {
            let mut d = Develop { blend, invert: false, adjustments: vec![Curves::default()] };
            assert_eq!(d.coverage(55, 177), expected);
            d.invert = true;
            assert_eq!(d.coverage(55, 177), 255 - expected);
        }
    }

    #[test]
    fn refuse_an_invalid_late_edit_before_any_channel_output() {
        let mut d = Develop { blend: Combine::Intersect, invert: false, adjustments: vec![] };
        assert!(d.validate().is_err());
        d.adjustments.resize(4, Curves::default());
        assert!(d.validate().is_ok());
        d.adjustments[3].blue.clear();
        assert!(d.validate().is_err());
    }
}
