use crate::{ColorControl, Control, controls::label_ok, recipe::Recipe};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A complete set of named control values. A variation never changes the operation or resources.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Variation {
    pub name: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sliders: BTreeMap<String, f32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub colors: BTreeMap<String, [f32; 3]>,
}

/// Validated controls in the exact order expected by this import.
#[derive(Clone, Debug, PartialEq)]
pub struct VariationChoice {
    pub name: String,
    values: Vec<f32>,
}

impl VariationChoice {
    pub fn values(&self) -> &[f32] {
        &self.values
    }

    /// Replace all control values together. Returns true only when a new preview is needed.
    pub fn select(&self, values: &mut [f32]) -> bool {
        if values.len() != self.values.len() || values == self.values.as_slice() {
            return false;
        }
        values.copy_from_slice(&self.values);
        true
    }
}

impl Variation {
    pub const LIMIT: usize = 12;

    fn resolve(&self, controls: &[Control], colors: &[ColorControl]) -> Result<VariationChoice, String> {
        if self.sliders.len() != controls.len() || self.colors.len() != colors.len() || (controls.is_empty() && colors.is_empty()) {
            return Err(format!("Save one value for each package control in {}.", self.name));
        }
        let mut values = Vec::with_capacity(controls.len() + colors.len() * 3);
        for c in controls {
            let value = self.sliders.get(&c.label).ok_or_else(|| format!("{} needs a slider named {}.", self.name, c.label))?;
            if !c.kind.accepts(c.min, c.max, *value) {
                return Err(format!("{} needs {} between {} and {}.", self.name, c.label, c.min, c.max));
            }
            values.push(*value);
        }
        for c in colors {
            let rgb = self.colors.get(&c.label).ok_or_else(|| format!("{} needs a color named {}.", self.name, c.label))?;
            if !rgb.iter().all(|v| (0.0..=1.0).contains(v)) {
                return Err(format!("Use unit RGB values for {} in {}.", c.label, self.name));
            }
            values.extend_from_slice(rgb);
        }
        Ok(VariationChoice { name: self.name.clone(), values })
    }
}

impl Recipe {
    pub(crate) fn resolve_variations(&self, controls: &[Control], colors: &[ColorControl]) -> Result<Vec<VariationChoice>, String> {
        if self.variations.is_empty() {
            return Ok(Vec::new());
        }
        if self.api[1] < 17 || self.variations.len() > Variation::LIMIT {
            return Err("Use API 1.17 with at most twelve variations.".into());
        }
        self.variations
            .iter()
            .enumerate()
            .map(|(i, v)| {
                if !label_ok(&v.name) || self.variations[..i].iter().any(|prior| prior.name.eq_ignore_ascii_case(&v.name)) {
                    return Err("Choose a unique variation name with 1–32 letters, digits, spaces or simple unit symbols.".into());
                }
                v.resolve(controls, colors)
            })
            .collect()
    }
}
