//! Package controls substitute bounded numbers into constant registers before a job starts.

use crate::recipe::{Field, Node, Recipe};
use serde::{Deserialize, Serialize};

/// One native slider, bound to an entire scalar constant or one component of a vector.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slider {
    pub label: String,
    pub node: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis: Option<u8>,
    pub min: f32,
    pub max: f32,
}

/// Presentation data only. The immutable import owns the binding and validates each edited value.
#[derive(Clone, Debug, PartialEq)]
pub struct Control {
    pub label: String,
    pub min: f32,
    pub max: f32,
    pub default: f32,
}

/// A package-defined color control targeting one entire constant.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ColorBinding {
    pub label: String,
    pub node: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ColorControl {
    pub label: String,
    pub default: [f32; 3],
}

impl ColorControl {
    /// A picker displays RGB codes. Keep the author's exact float values until an actual edit.
    pub fn edit(value: &mut [f32; 3], show: impl FnOnce(&mut [u8; 3]) -> bool) -> bool {
        let mut rgb = value.map(|v| (v * 255.0).round() as u8);
        if !show(&mut rgb) {
            return false;
        }
        *value = rgb.map(|v| f32::from(v) / 255.0);
        true
    }
}

pub(crate) fn label_ok(label: &str) -> bool {
    (1..=32).contains(&label.chars().count()) && label.trim() == label && label.chars().all(|c| c.is_alphanumeric() || " -_./%()°".contains(c))
}

impl Slider {
    fn write(&self, field: &mut Field, value: f32) -> Result<(), String> {
        if !(self.min..=self.max).contains(&value) {
            return Err(format!("{} must be between {} and {}.", self.label, self.min, self.max));
        }
        let Some(Node::Constant(v)) = field.nodes.get_mut(usize::from(self.node)) else {
            return Err("A slider must target a constant.".into());
        };
        match self.axis {
            None => *v = [value; 3],
            Some(axis) => *v.get_mut(usize::from(axis)).ok_or("Select component 0, 1 or 2.")? = value,
        }
        Ok(())
    }
}

impl Recipe {
    /// Recover the author's default controls without executing an expression.
    pub fn controls(&self) -> Result<Vec<Control>, String> {
        if self.sliders.is_empty() {
            return Ok(Vec::new());
        }
        if self.api[1] < 3 || self.sliders.len() > 8 {
            return Err("Up to eight sliders are supported starting with recipe API 1.3.".into());
        }
        let field = self.field.as_ref().ok_or("Sliders require a field.")?;
        let mut controls = Vec::with_capacity(self.sliders.len());
        for (index, slider) in self.sliders.iter().enumerate() {
            let Slider { label, node, axis, min, max } = slider;
            if !label_ok(label) {
                return Err("Use 1–32 letters, digits, spaces or simple unit symbols for a control label.".into());
            }
            if self.sliders[..index]
                .iter()
                .any(|s| s.label.eq_ignore_ascii_case(label) || (s.node == *node && (s.axis.is_none() || axis.is_none() || s.axis == *axis)))
            {
                return Err(format!("Control {label} repeats a label or overlaps another control."));
            }
            let Some(Node::Constant([x, y, z])) = field.nodes.get(usize::from(*node)).copied() else {
                return Err(format!("{label} must target a constant register."));
            };
            let default = match axis {
                None if x == y && y == z => x,
                None => return Err(format!("Choose one axis of the vector for {label}.")),
                Some(c) => *[x, y, z].get(usize::from(*c)).ok_or("Select component 0, 1 or 2.")?,
            };
            if !(-65536.0..=65536.0).contains(min) || !(-65536.0..=65536.0).contains(max) || min >= max || !(*min..=*max).contains(&default) {
                return Err(format!("Give {label} an increasing range within ±65536 that includes its default."));
            }
            controls.push(Control { label: label.clone(), min: *min, max: *max, default });
        }
        Ok(controls)
    }

    pub fn colors(&self) -> Result<Vec<ColorControl>, String> {
        if self.colors.is_empty() {
            return Ok(Vec::new());
        }
        if self.api[1] < 11 || self.colors.len() > 4 || self.sliders.len() + self.colors.len() > 8 {
            return Err("Use recipe API 1.11 with at most four colors and eight total controls.".into());
        }
        let field = self.field.as_ref().ok_or("Color controls require a field.")?;
        let mut colors = Vec::with_capacity(self.colors.len());
        for (i, ColorBinding { label, node }) in self.colors.iter().enumerate() {
            if !label_ok(label) {
                return Err("Use 1–32 letters, digits, spaces or simple unit symbols for a color label.".into());
            }
            if self.sliders.iter().any(|s| s.label.eq_ignore_ascii_case(label) || s.node == *node)
                || self.colors[..i].iter().any(|c| c.label.eq_ignore_ascii_case(label) || c.node == *node)
            {
                return Err(format!("Color {label} repeats a label or overlaps another control."));
            }
            let Some(Node::Constant(value)) = field.nodes.get(usize::from(*node)) else {
                return Err(format!("{label} must target a constant register."));
            };
            if !value.iter().all(|x| (0.0..=1.0).contains(x)) {
                return Err(format!("Use RGB channels from 0 to 1 for {label}."));
            }
            colors.push(ColorControl { label: label.clone(), default: *value });
        }
        Ok(colors)
    }

    pub(crate) fn bind_controls(&self, values: &[f32]) -> Result<Option<Field>, String> {
        if values.len() != self.sliders.len() + 3 * self.colors.len() {
            return Err("Supply the reviewed slider values followed by RGB triples.".into());
        }
        let Some(mut field) = self.field.clone() else { return Ok(None) };
        for (slider, &value) in self.sliders.iter().zip(values) {
            slider.write(&mut field, value)?;
        }
        for (binding, values) in self.colors.iter().zip(values[self.sliders.len()..].chunks_exact(3)) {
            let Some(Node::Constant(rgb)) = field.nodes.get_mut(usize::from(binding.node)) else {
                return Err("A color must target a constant.".into());
            };
            if !values.iter().all(|v| (0.0..=1.0).contains(v)) {
                return Err(format!("Keep {} in the unit RGB range.", binding.label));
            }
            rgb.copy_from_slice(values);
        }
        Ok(Some(field))
    }
}
