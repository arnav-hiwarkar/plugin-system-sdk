//! Package controls substitute bounded numbers into constant registers before a job starts.

use crate::recipe::{Field, Node, Recipe};
use serde::{Deserialize, Serialize};

/// Numeric registers stay scalar. The host owns the widgets and the package supplies data.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ControlKind {
    #[default]
    Continuous,
    Integer,
    Toggle,
    Choice(Vec<String>),
}

impl ControlKind {
    pub fn is_continuous(&self) -> bool {
        matches!(self, Self::Continuous)
    }

    pub fn accepts(&self, min: f32, max: f32, value: f32) -> bool {
        value.is_finite() && (min..=max).contains(&value) && (self.is_continuous() || value.fract() == 0.0)
    }

    fn valid_range(&self, min: f32, max: f32) -> bool {
        match self {
            Self::Continuous => true,
            Self::Integer => min.fract() == 0.0 && max.fract() == 0.0,
            Self::Toggle => min == 0.0 && max == 1.0,
            Self::Choice(names) => {
                (2..=8).contains(&names.len())
                    && min == 0.0
                    && max == (names.len() - 1) as f32
                    && names
                        .iter()
                        .enumerate()
                        .all(|(i, name)| label_ok(name) && !name.contains("  ") && !names[..i].iter().any(|other| other.eq_ignore_ascii_case(name)))
            }
        }
    }

    #[cfg(feature = "author")]
    pub(crate) fn expression(&self, [value, min, max]: [f32; 3], label: &str) -> Result<String, String> {
        if !self.valid_range(min, max) || !label_ok(label) || label.contains("  ") {
            return Err("Check the control range and label. Choices need 2–8 distinct names with single spaces.".into());
        }
        Ok(match self {
            Self::Continuous => format!("slider {value} {min} {max} {label}"),
            Self::Integer => format!("integer {value} {min} {max} {label}"),
            Self::Toggle => format!("toggle {value} {label}"),
            Self::Choice(names) => format!("choice {value} {label} | {}", names.join(" | ")),
        })
    }
}

/// One native numeric control, bound to an entire scalar constant or one component of a vector.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slider {
    pub label: String,
    pub node: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis: Option<u8>,
    pub min: f32,
    pub max: f32,
    #[serde(default, skip_serializing_if = "ControlKind::is_continuous")]
    pub kind: ControlKind,
}

/// A display rule reads one earlier switch or named choice. Stored values do not change when hidden.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Condition {
    pub control: String,
    pub equals: u8,
}

/// A named numeric value. It edits the same reviewed register as the slider.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PanelStop {
    pub label: String,
    pub value: f32,
}

/// Additional host-drawn editors for numeric bindings. No callbacks or executable markup.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControlView {
    #[default]
    Auto,
    Dial,
    Meter,
    Pad,
    Curve,
    Button,
    Segments,
}

impl ControlView {
    fn automatic(&self) -> bool {
        *self == Self::Auto
    }
}

/// Optional presentation for one named scalar. The host owns the widgets and typography.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ControlStyle {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub section: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub hint: String,
    #[serde(skip_serializing_if = "disabled")]
    pub logarithmic: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub when: Option<Condition>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub unit: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub stops: Vec<PanelStop>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nudge: Option<f32>,
    #[serde(skip_serializing_if = "disabled")]
    pub inline: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub tab: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub group: String,
    #[serde(skip_serializing_if = "ControlView::automatic")]
    pub view: ControlView,
    #[serde(skip_serializing_if = "disabled")]
    pub compact: bool,
}

fn disabled(v: &bool) -> bool {
    !*v
}

impl ControlStyle {
    pub fn uses_workspace(&self) -> bool {
        self.compact || self.view != ControlView::Auto || !self.tab.is_empty() || !self.group.is_empty()
    }

    pub fn uses_panel_tools(&self) -> bool {
        self.inline || self.nudge.is_some() || !self.unit.is_empty() || !self.stops.is_empty()
    }

    fn validate(&self, slider: &Slider) -> Result<(), String> {
        if [&self.tab, &self.group].into_iter().any(|s| !s.is_empty() && !label_ok(s)) {
            return Err("Tab and group names must use 1–32 plain label characters.".into());
        }
        let compatible = match self.view {
            ControlView::Auto => true,
            ControlView::Button => slider.kind == ControlKind::Toggle,
            ControlView::Segments => matches!(slider.kind, ControlKind::Choice(_)),
            _ => slider.kind.is_continuous(),
        };
        if !compatible {
            return Err(format!("{} needs a display compatible with its control type.", slider.label));
        }
        if self.inline && !matches!(slider.kind, ControlKind::Choice(_)) {
            return Err("Only a named choice can use an inline selector.".into());
        }
        if (!self.stops.is_empty() || self.nudge.is_some() || !self.unit.is_empty())
            && !matches!(slider.kind, ControlKind::Continuous | ControlKind::Integer)
        {
            return Err("Stops, units and nudges need a numeric slider.".into());
        }
        if !self.unit.is_empty() && (!label_ok(&self.unit) || self.unit.chars().count() > 10) {
            return Err("Use a plain unit label of at most ten characters.".into());
        }
        if let Some(step) = self.nudge
            && !(step > 0.0
                && step <= slider.max - slider.min
                && (slider.kind.is_continuous() || step.fract() == 0.0)
                && slider.min + step > slider.min
                && slider.max - step < slider.max)
        {
            return Err("Use a positive, representable nudge no larger than the range. Integer sliders need a whole step.".into());
        }
        if self.stops.len() > 6
            || self.stops.iter().enumerate().any(|(i, stop)| {
                !label_ok(&stop.label)
                    || !slider.kind.accepts(slider.min, slider.max, stop.value)
                    || self.stops[..i].iter().any(|s| s.label.eq_ignore_ascii_case(&stop.label) || s.value == stop.value)
            })
        {
            return Err(format!("Use up to six distinct names and values within the range of {}.", slider.label));
        }
        if !self.section.is_empty() && !label_ok(&self.section) {
            return Err("Choose a section heading up to 32 characters.".into());
        }
        if self.hint.chars().count() > 120
            || !self.hint.chars().all(|c| c.is_alphanumeric() || " -_./%()°,+!?".contains(c))
            || self.hint.trim() != self.hint
        {
            return Err("Use up to 120 characters of plain help text on one line.".into());
        }
        if self.logarithmic && (!slider.kind.is_continuous() || slider.min <= 0.0) {
            return Err(format!("{} needs a positive continuous range for logarithmic editing.", slider.label));
        }
        Ok(())
    }
}

/// Presentation data only. The immutable import owns the binding and validates each edited value.
#[derive(Clone, Debug, PartialEq)]
pub struct Control {
    pub style: ControlStyle,
    pub label: String,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub kind: ControlKind,
}

/// Optional direct manipulation for two continuous unit controls. Indexes address the reviewed values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ControlPoint {
    pub label: String,
    pub x: usize,
    pub y: usize,
}

impl Control {
    /// The same bounded step in every control surface. A stale or malformed
    /// value cannot be repaired into a valid action by stepping it.
    pub fn nudged(&self, value: f32, increase: bool) -> Option<f32> {
        if !self.kind.accepts(self.min, self.max, value) {
            return None;
        }
        let step = self.style.nudge?;
        let next = (value + if increase { step } else { -step }).clamp(self.min, self.max);
        (next != value && self.kind.accepts(self.min, self.max, next)).then_some(next)
    }

    /// Resolve nested disclosure without changing the binding order or author defaults.
    pub fn visible(controls: &[Self], mut index: usize, values: &[f32]) -> bool {
        while let Some(c) = controls.get(index) {
            let Some(rule) = &c.style.when else {
                return true;
            };
            let Some(driver) = controls[..index].iter().position(|v| v.label == rule.control) else {
                return false;
            };
            let value = values.get(driver).copied().unwrap_or(controls[driver].default);
            if value != f32::from(rule.equals) {
                return false;
            }
            index = driver;
        }
        false
    }
    /// Pair "Name X" with "Name Y" without changing control order or removing numeric input.
    pub fn points(controls: &[Self]) -> Vec<ControlPoint> {
        let unit = |c: &Self| c.kind.is_continuous() && c.min == 0.0 && c.max == 1.0;
        controls
            .iter()
            .enumerate()
            .filter(|(_, c)| unit(c))
            .filter_map(|(x, c)| {
                let label = c.label.strip_suffix(" X")?;
                if label.is_empty() || label.trim() != label {
                    return None;
                }
                let y = controls.iter().position(|v| unit(v) && v.label.strip_suffix(" Y") == Some(label))?;
                Some(ControlPoint { label: label.to_owned(), x, y })
            })
            .collect()
    }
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
        if !self.kind.accepts(self.min, self.max, value) {
            return Err(format!("{} needs a valid control value from {} to {}.", self.label, self.min, self.max));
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
    fn capacity(&self) -> usize {
        match self.api[1] {
            0..=24 => 8,
            25..=35 => 16,
            _ => 32,
        }
    }

    /// Recover the author's default controls without executing an expression.
    pub fn controls(&self) -> Result<Vec<Control>, String> {
        if !self.layout.is_empty() {
            if self.api[1] < 25 || self.layout.len() > self.capacity() {
                return Err("Use up to 16 layout entries at API 1.25, or 32 at API 1.36.".into());
            }
            for (label, style) in &self.layout {
                let slider =
                    self.sliders.iter().find(|s| s.label == *label).ok_or_else(|| format!("No scalar control named {label} in this layout."))?;
                style.validate(slider)?;
                if style.uses_workspace() && self.api[1] < 36 {
                    return Err(format!("{label} needs API 1.36 for workspace controls."));
                }
                if style.uses_panel_tools() && self.api[1] < 29 {
                    return Err(format!("{label} needs API 1.29 for panel tools."));
                }
                if let Some(rule) = &style.when {
                    let valid = self.sliders.iter().take_while(|s| s.label != *label).any(|s| {
                        s.label == rule.control
                            && matches!(&s.kind, ControlKind::Toggle | ControlKind::Choice(_))
                            && s.kind.accepts(s.min, s.max, f32::from(rule.equals))
                    });
                    if self.api[1] < 28 || !valid {
                        return Err(format!("{label} needs API 1.28 and a valid state on an earlier switch or choice."));
                    }
                }
            }
        }
        if self.sliders.is_empty() {
            return Ok(Vec::new());
        }
        if self.api[1] < 3 || self.sliders.len() > self.capacity() {
            return Err("Use 8 sliders at API 1.3, 16 at 1.25 or 32 at 1.36.".into());
        }
        let field = self.field.as_ref().ok_or("Sliders require a field.")?;
        let mut controls = Vec::with_capacity(self.sliders.len());
        for (index, slider) in self.sliders.iter().enumerate() {
            let Slider { label, node, axis, min, max, kind } = slider;
            if !kind.is_continuous() && self.api[1] < 21 {
                return Err("Integers, toggles and named choices require API 1.21.".into());
            }
            if !kind.valid_range(*min, *max) {
                return Err(format!("Check the bounds for {label}. Use whole numbers and 2–8 distinct names for a choice."));
            }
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
            if !(-65536.0..=65536.0).contains(min) || !(-65536.0..=65536.0).contains(max) || min >= max || !kind.accepts(*min, *max, default) {
                return Err(format!("Give {label} an increasing range within ±65536 that includes its default."));
            }
            controls.push(Control {
                style: self.layout.get(label).cloned().unwrap_or_default(),
                label: label.clone(),
                min: *min,
                max: *max,
                default,
                kind: kind.clone(),
            });
        }
        crate::panel::validate(&controls)?;
        Ok(controls)
    }

    pub fn colors(&self) -> Result<Vec<ColorControl>, String> {
        if self.colors.is_empty() {
            return Ok(Vec::new());
        }
        let capacity = self.capacity();
        if self.api[1] < 11 || self.colors.len() > (capacity / 2).min(8) || self.sliders.len() + self.colors.len() > capacity {
            return Err(
                "Use at most 4 colors and 8 total controls at API 1.11, or 8 colors and 16 total at API 1.25, or 8 colors and 32 total at API 1.36."
                    .into(),
            );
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
        for (binding, values) in self.colors.iter().zip(values[self.sliders.len()..].as_chunks::<3>().0) {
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

/// Draw one reviewed parameter using the caller's egui version. Returns true on a user edit.
#[macro_export]
macro_rules! control_widget {
    ($ui:expr, $control:expr, $value:expr) => {{
        let ui = &mut *$ui;
        let control: &$crate::Control = $control;
        let value: &mut f32 = $value;
        if !control.style.section.is_empty() {
            ui.separator();
            ui.strong(control.style.section.as_str());
        }
        if !control.style.hint.is_empty() {
            ui.weak(control.style.hint.as_str());
        }
        $crate::control_widget!(@field ui, control, value)
    }};
    (@field $ui:expr, $control:expr, $value:expr) => {{
        let ui = &mut *$ui;
        let control: &$crate::Control = $control;
        let value: &mut f32 = $value;
        let label = control.label.as_str();
        let mut edited = match &control.kind {
            $crate::ControlKind::Continuous | $crate::ControlKind::Integer => {
                let caption = ui.label(label);
                let integer = matches!(control.kind, $crate::ControlKind::Integer);
                let mut next = *value;
                let speed = control.style.nudge.unwrap_or(if integer { 1.0 } else { (control.max - control.min) / 200.0 });
                let mut touched = false;
                ui.horizontal_wrapped(|ui| {
                    let mut number = egui::DragValue::new(&mut next)
                        .range(control.min..=control.max)
                        .speed(speed)
                        .suffix(control.style.unit.as_str())
                        .clamp_existing_to_range(false);
                    if integer {
                        number = number.fixed_decimals(0);
                    }
                    touched = ui.add(number).labelled_by(caption.id).changed();
                    if touched && integer {
                        next = next.round();
                    }
                    let room = ui.available_width();
                    if room >= 56.0 {
                        ui.spacing_mut().slider_width = room.min(280.);
                        let mut slider = egui::Slider::new(&mut next, control.min..=control.max)
                            .clamping(egui::SliderClamping::Edits)
                            .show_value(false)
                            .logarithmic(control.style.logarithmic);
                        if integer {
                            slider = slider.integer();
                        }
                        touched |= ui.add(slider).labelled_by(caption.id).changed();
                    }
                });
                if touched && next != *value && control.kind.accepts(control.min, control.max, next) {
                    *value = next;
                    true
                } else {
                    false
                }
            }
            $crate::ControlKind::Toggle if control.style.view == $crate::ControlView::Button => {
                let mut on = *value == 1.0;
                let changed = ui.toggle_value(&mut on, label).changed();
                if changed {
                    *value = if on { 1.0 } else { 0.0 };
                }
                changed
            }
            $crate::ControlKind::Toggle => {
                let mut on = *value == 1.0;
                let changed = ui.checkbox(&mut on, label).changed();
                if changed {
                    *value = if on { 1.0 } else { 0.0 };
                }
                changed
            }
            $crate::ControlKind::Choice(names) if control.style.inline || control.style.view == $crate::ControlView::Segments => {
                let mut changed = false;
                ui.horizontal_wrapped(|ui| {
                    ui.label(label);
                    for (i, name) in names.iter().enumerate() {
                        changed |= ui.selectable_value(value, i as f32, name.as_str()).changed();
                    }
                });
                changed
            }
            $crate::ControlKind::Choice(names) => {
                let mut changed = false;
                ui.vertical(|ui| {
                    let caption = ui.label(label);
                    egui::ComboBox::from_id_salt(("plugin-choice", label))
                        .width(ui.available_width().min(240.0))
                        .truncate()
                        .selected_text(names.get(*value as usize).map_or("", String::as_str))
                        .show_ui(ui, |ui| {
                            for (i, name) in names.iter().enumerate() {
                                changed |= ui.selectable_value(value, i as f32, name.as_str()).changed();
                            }
                        }).response.labelled_by(caption.id);
                });
                changed
            }
        };
        if control.style.nudge.is_some() || !control.style.stops.is_empty() {
            ui.horizontal_wrapped(|ui| {
                if let Some(step) = control.style.nudge {
                    for (direction, increase) in [("Decrease", false), ("Increase", true)] {
                        let next = control.nudged(*value, increase).unwrap_or(*value);
                        if ui
                            .add_enabled(next != *value, egui::Button::new(format!("{direction} {step}{}", control.style.unit)))
                            .on_hover_text(label)
                            .clicked()
                        {
                            *value = next;
                            edited = true;
                        }
                    }
                }
                for stop in &control.style.stops {
                    edited |= ui
                        .selectable_value(value, stop.value, stop.label.as_str())
                        .on_hover_text(format!("{} · {}{}", label, stop.value, control.style.unit))
                        .changed();
                }
            });
        }
        edited
    }};
}
