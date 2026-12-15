use super::{Draft, Recipe};
use crate::{Variation, recipe::API};

impl Variation {
    /// Capture all exposed defaults, independent of the order and register numbers in a program.
    pub fn capture(name: &str, recipe: &Recipe) -> Result<Self, String> {
        let controls = recipe.controls()?;
        let colors = recipe.colors()?;
        if controls.is_empty() && colors.is_empty() {
            return Err("Add a slider or color picker before saving variations.".into());
        }
        if !crate::controls::label_ok(name) {
            return Err("Choose a name with 1–32 letters, digits, spaces or simple unit symbols.".into());
        }
        Ok(Self {
            name: name.into(),
            sliders: controls.into_iter().map(|c| (c.label, c.default)).collect(),
            colors: colors.into_iter().map(|c| (c.label, c.default)).collect(),
        })
    }
}

impl Draft {
    /// Copy only exposed default values. The recipient decides which labels and ranges are legal.
    pub fn with_variation(&self, name: &str, source: &Self) -> Result<Self, String> {
        if self.settings.operation() != source.settings.operation() {
            return Err("Choose defaults for the same operation.".into());
        }
        let mut next = self.clone();
        next.api = API;
        next.variations.push(Variation::capture(name, &source.recipe()?)?);
        next.prepare()?.1.pack()?;
        Ok(next)
    }

    pub fn without_variation(&self, name: &str) -> Result<Self, String> {
        let mut next = self.clone();
        let i = self.variation_index(name)?;
        next.variations.remove(i);
        Ok(next)
    }

    /// Replace one stored choice with the current defaults, preserving menu order.
    pub fn update_variation(&self, name: &str) -> Result<Self, String> {
        let i = self.variation_index(name)?;
        let mut next = self.clone();
        next.variations[i] = Variation::capture(name, &self.recipe()?)?;
        next.prepare()?.1.pack()?;
        Ok(next)
    }

    fn variation_index(&self, name: &str) -> Result<usize, String> {
        self.variations.iter().position(|v| v.name == name).ok_or_else(|| format!("No variation named {name:?}."))
    }

    /// Set all defaults together, preserving the named program and the stored choices.
    pub fn use_variation(&self, name: &str) -> Result<Self, String> {
        let index = self.variation_index(name)?;
        let recipe = self.recipe()?;
        let controls = recipe.controls()?;
        let colors = recipe.colors()?;
        let choices = recipe.resolve_variations(&controls, &colors)?;
        let values = choices[index].values();
        let mut next = self.clone();
        if let Some(lines) = &mut next.program {
            for (slider, value) in recipe.sliders.iter().zip(values) {
                write_slider(lines, slider, *value)?;
            }
            for (binding, &rgb) in recipe.colors.iter().zip(values[controls.len()..].as_chunks::<3>().0) {
                write_color(lines, binding, rgb)?;
            }
        } else {
            next.field = recipe.bind_controls(values)?;
        }
        next.prepare()?.1.pack()?;
        Ok(next)
    }

    pub(super) fn project_variations(&mut self) -> Result<(), String> {
        if self.variations.is_empty() {
            return Ok(());
        }
        let saved = std::mem::take(&mut self.variations);
        let recipe = self.recipe()?;
        if recipe.sliders.is_empty() && recipe.colors.is_empty() {
            return Ok(());
        }
        let defaults = Variation::capture("Defaults", &recipe)?;
        for previous in saved {
            let mut projected = defaults.clone();
            projected.name = previous.name;
            let mut kept = false;
            for (key, v) in &mut projected.sliders {
                if let Some(&old) = previous.sliders.get(key) {
                    *v = old;
                    kept = true;
                }
            }
            for (key, v) in &mut projected.colors {
                if let Some(&old) = previous.colors.get(key) {
                    *v = old;
                    kept = true;
                }
            }
            if kept {
                self.variations.push(projected);
            }
        }
        Ok(())
    }
}

pub(super) fn write_slider(lines: &mut [String], slider: &crate::Slider, value: f32) -> Result<(), String> {
    assign(lines, slider.node, &format!("slider {} {} {} {}", value, slider.min, slider.max, slider.label))
}

pub(super) fn write_color(lines: &mut [String], binding: &crate::ColorBinding, [r, g, b]: [f32; 3]) -> Result<(), String> {
    assign(lines, binding.node, &format!("color {r} {g} {b} {}", binding.label))
}

fn assign(lines: &mut [String], node: u8, expression: &str) -> Result<(), String> {
    let line = lines.get_mut(usize::from(node)).ok_or("Missing control assignment.")?;
    let (name, _) = line.split_once('=').ok_or("Expected a named control.")?;
    let next = format!("{} = {expression}", name.trim());
    if next.len() > 256 {
        return Err("Shorten the control label or variable name.".into());
    }
    *line = next;
    Ok(())
}
