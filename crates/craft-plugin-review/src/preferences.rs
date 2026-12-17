//! Portable numeric defaults for the current package draft.

pub mod files;

use crate::{Control, Status};
use serde::{Deserialize, Serialize};

/// Maximum UTF-8 size, including whitespace.
pub const MAX_BYTES: usize = 8192;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Preset {
    format: u8,
    id: String,
    version: [u32; 3],
    digest: String,
    controls: Vec<(String, f64)>,
    rgb: Vec<[f64; 3]>,
}

fn layout(controls: &[Control], values: &[f32]) -> Result<usize, &'static str> {
    let tail = values.len().checked_sub(controls.len()).ok_or("Missing control values.")?;
    if values.is_empty() || tail % 3 != 0 || tail / 3 > 8 || controls.len() + tail / 3 > 32 {
        return Err("Expected up to 32 package controls including up to eight RGB colors.");
    }
    Ok(tail / 3)
}

fn scalar(control: &Control, value: f64) -> Result<f32, &'static str> {
    let number = value as f32;
    if !control.kind.accepts(control.min, control.max, number) || (!control.kind.is_continuous() && value != f64::from(number)) {
        return Err("Check the control ranges, whole numbers, switches and choice indexes.");
    }
    Ok(number)
}

fn channel(value: f64) -> Result<f32, &'static str> {
    if !(0.0..=1.0).contains(&value) {
        return Err("Each RGB channel must be between 0 and 1.");
    }
    Ok(value as f32)
}

/// Encode only the package identity and reviewed numeric draft, in binding order.
pub fn encode(status: &Status, controls: &[Control], values: &[f32]) -> Result<String, &'static str> {
    layout(controls, values)?;
    let (numbers, colors) = values.split_at(controls.len());
    let mut preset =
        Preset { format: 1, id: status.id.clone(), version: status.version, digest: status.digest.clone(), controls: Vec::new(), rgb: Vec::new() };
    for (control, &number) in controls.iter().zip(numbers) {
        scalar(control, number.into())?;
        preset.controls.push((control.label.clone(), number.into()));
    }
    for rgb in colors.as_chunks::<3>().0 {
        let triple = rgb.map(f64::from);
        for value in triple {
            channel(value)?;
        }
        preset.rgb.push(triple);
    }
    let text = serde_json::to_string(&preset).map_err(|_| "Could not encode the preset.")?;
    bounded(&text)?;
    Ok(text)
}

fn bounded(text: &str) -> Result<(), &'static str> {
    if text.len() > MAX_BYTES {
        return Err("Preset exceeds 8 KiB. Replace it with a smaller preset.");
    }
    Ok(())
}

fn replace(values: &mut [f32], next: &[f32]) -> bool {
    if values == next {
        return false;
    }
    values.copy_from_slice(next);
    true
}

/// Validate against the current reviewed package before replacing any draft values.
pub fn apply(status: &Status, controls: &[Control], values: &mut [f32], text: &str) -> Result<bool, &'static str> {
    bounded(text)?;
    let colors = layout(controls, values)?;
    let invalid = "Paste a complete preset JSON object with only the expected fields.";
    if !text.trim_start().starts_with('{') {
        return Err(invalid);
    }
    let preset: Preset = serde_json::from_str(text).map_err(|_| invalid)?;
    if preset.format != 1 {
        return Err("Unsupported preset format.");
    }
    if preset.id != status.id || preset.version != status.version || preset.digest != status.digest {
        return Err("Use a preset from this exact package and version.");
    }
    if preset.controls.len() != controls.len() || preset.rgb.len() != colors {
        return Err("The preset has a different number of controls or colors.");
    }
    let mut next = Vec::with_capacity(values.len());
    for (control, (label, number)) in controls.iter().zip(preset.controls) {
        if label != control.label {
            return Err("Control names or their order differ from this package.");
        }
        next.push(scalar(control, number)?);
    }
    for value in preset.rgb.into_iter().flatten() {
        next.push(channel(value)?);
    }
    Ok(replace(values, &next))
}

/// Restore all scalar defaults, including conditional rows. Leave color values alone.
pub fn reset(controls: &[Control], values: &mut [f32]) -> Result<bool, &'static str> {
    layout(controls, values)?;
    let defaults = controls.iter().map(|c| scalar(c, c.default.into())).collect::<Result<Vec<_>, _>>()?;
    Ok(replace(&mut values[..controls.len()], &defaults))
}

/// Render in the host's egui version. Returns true only after a change to the draft.
#[macro_export]
macro_rules! preference_panel {
    ($ui:expr, $status:expr, $controls:expr, $values:expr $(,)?) => {{
        fn render_preferences(ui: &mut egui::Ui, status: &$crate::Status, controls: &[$crate::Control], values: &mut [f32]) -> bool {
            use $crate::preferences;
            if values.is_empty() && controls.is_empty() {
                return false;
            }
            let id = ui.make_persistent_id(("package presets", &status.id, status.version, &status.digest));
            let mut changed = false;
            egui::CollapsingHeader::new("Package presets").id_salt(id).show(ui, |ui| {
                let (mut text, mut message, previous) = ui.ctx().data_mut(|data| data.get_temp::<(String, String, Vec<f32>)>(id)).unwrap_or_default();
                if previous.as_slice() != values {
                    message.clear();
                }
                ui.label("Includes all numeric controls and colors, even on hidden rows. Changes affect this draft only.");
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Copy preset").clicked() {
                        message = match preferences::encode(status, controls, values) {
                            Ok(json) => {
                                ui.ctx().copy_text(json);
                                "Preset sent to clipboard."
                            }
                            Err(error) => error,
                        }
                        .into();
                    }
                    if !controls.is_empty() && ui.button("Reset numbers").on_hover_text("Restore package defaults and keep colors").clicked() {
                        message = match preferences::reset(controls, values) {
                            Ok(edit) => {
                                changed |= edit;
                                "Numbers at package defaults. Colors unchanged."
                            }
                            Err(error) => error,
                        }
                        .into();
                    }
                });
                let label = ui.label("Paste preset JSON (8 KiB max)");
                egui::ScrollArea::vertical().max_height(80.0).show(ui, |ui| {
                    let field = egui::TextEdit::multiline(&mut text)
                        .id(id.with("json"))
                        .desired_rows(2)
                        .desired_width(ui.available_width())
                        .char_limit(preferences::MAX_BYTES + 1)
                        .lock_focus(false);
                    if ui.add(field).labelled_by(label.id).changed() {
                        message.clear();
                    }
                });
                if ui.add_enabled(!text.is_empty(), egui::Button::new("Apply to draft")).clicked() {
                    message = match preferences::apply(status, controls, values, &text) {
                        Ok(edit) => {
                            changed |= edit;
                            if edit { "Preset applied to draft." } else { "Draft already matches." }
                        }
                        Err(error) => error,
                    }
                    .into();
                }
                if !message.is_empty() {
                    let notice = ui.label(message.as_str());
                    ui.ctx().accesskit_node_builder(notice.id, |node| node.set_live(egui::accesskit::Live::Polite));
                }
                ui.ctx().data_mut(|data| data.insert_temp(id, (text, message, values.to_vec())));
            });
            changed
        }
        render_preferences($ui, $status, $controls, $values)
    }};
}

#[cfg(test)]
mod tests;
