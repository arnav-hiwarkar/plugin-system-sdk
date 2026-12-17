//! Selection-scoped planning for a mask, optional repair and ordered native adjustments.
use craft_field::{
    adjust::Curves,
    matte::{Matte, Operation, Source},
    retouch::Retouch,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Finish {
    pub matte: Matte,
    pub retouch: Option<Retouch>,
    pub adjustments: Vec<Curves>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Output {
    Correction,
    Curves(usize),
}
impl Finish {
    pub fn validate(&self) -> Result<(), &'static str> {
        self.matte.validate()?;
        if !matches!(self.matte.source, Source::Alpha | Source::Luminance)
            || self.matte.operation != Operation::ReplaceMask
            || !self.matte.limit_to_selection
        {
            return Err("Use selected pixels and an alpha or luminance mask on new layers only.");
        }
        if self.adjustments.len() > 4 || self.retouch.is_none() && self.adjustments.is_empty() {
            return Err("Choose a retouch step or one to four adjustments.");
        }
        if let Some(r) = &self.retouch {
            r.validate()?;
        }
        self.adjustments.iter().try_for_each(Curves::validate)
    }
    /// Each output gets its own copy of the private matte. The original remains untouched.
    pub fn outputs(&self) -> Result<impl Iterator<Item = Output>, &'static str> {
        self.validate()?;
        Ok(self.retouch.as_ref().map(|_| Output::Correction).into_iter().chain((0..self.adjustments.len()).map(Output::Curves)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn order_is_fixed_and_source_mask_writes_are_impossible() {
        let mut plan = Finish {
            matte: Matte { limit_to_selection: true, ..Default::default() },
            retouch: Some(Default::default()),
            adjustments: vec![Curves::default(); 2],
        };
        assert_eq!(plan.outputs().unwrap().collect::<Vec<_>>(), [Output::Correction, Output::Curves(0), Output::Curves(1)]);
        plan.matte.operation = Operation::AddMask;
        assert!(plan.outputs().is_err());
        plan.matte.operation = Operation::ReplaceMask;
        plan.matte.source = Source::ExistingMask;
        assert!(plan.outputs().is_err());
        plan.matte.source = Source::Alpha;
        plan.adjustments.resize(5, Curves::default());
        assert!(plan.outputs().is_err());
        plan.adjustments.clear();
        assert!(plan.validate().is_ok());
        plan.retouch = None;
        assert!(plan.validate().is_err());
    }
}
