//! Compose typed source settings into a single reviewed PhotoCraft command.
use super::{Command, FileDialog, MAX_BYTES, Tool, Ui, egui, matte_fields, point_curves, retouch_fields, starter};
use craft_plugin_review::{
    field::{
        adjust::Curves,
        matte::{Operation, Source},
    },
    finish::{Finish, Output},
};

pub(super) fn new_tool() -> Result<Tool, String> {
    starter("finish", "org.example.finish")
}

fn reset(plan: &mut Finish) -> Result<String, String> {
    let Command::Finish(defaults) = new_tool()?.command else {
        return Err("The starter is missing its finishing stack.".into());
    };
    *plan = defaults;
    Ok("Restored Soft Proof settings. Package details are unchanged.".into())
}

#[derive(Clone, Copy)]
enum Import {
    Matte,
    Retouch,
    Replace,
    Append,
}

impl Import {
    fn pick(self, plan: &mut Finish) -> Option<Result<String, String>> {
        let path = FileDialog::new().add_filter("Tool source", &["json"]).pick_file()?;
        Some(
            craft_ext::bounded(&path, MAX_BYTES)
                .map_err(|e| e.to_string())
                .and_then(|bytes| Tool::read(&bytes))
                .and_then(|source| self.apply(plan, source)),
        )
    }

    fn apply(self, plan: &mut Finish, source: Tool) -> Result<String, String> {
        let mut next = plan.clone();
        let action = match (self, source.command) {
            (Self::Matte, Command::Matte(mut m)) => {
                if !matches!(m.source, Source::Luminance | Source::Alpha) {
                    return Err("Choose a luminance or alpha matte. Finish cannot sample an existing mask or use the selection as its source.".into());
                }
                if m.operation != Operation::ReplaceMask {
                    return Err("Choose a Replace mask recipe. Finish builds a fresh mask for each layer and cannot combine masks or write channels or selections.".into());
                }
                m.limit_to_selection = true;
                next.matte = m;
                "Copied the matte and limited it to selected pixels"
            }
            (Self::Matte, _) => return Err("Choose a Matte tool JSON file.".into()),
            (Self::Retouch, Command::Retouch(r)) => {
                next.retouch = Some(r);
                "Copied tone and texture settings"
            }
            (Self::Retouch, _) => return Err("Choose a Retouch tool JSON file. Finish uses the matte for coverage.".into()),
            (Self::Replace | Self::Append, command) => {
                let rows = match command {
                    Command::Curves(row) => vec![row],
                    Command::CurveStack(rows) => rows,
                    _ => return Err("Choose a Curves or CurveStack tool JSON file.".into()),
                };
                if matches!(self, Self::Replace) {
                    next.adjustments = rows;
                    "Replaced all Curves"
                } else {
                    if next.adjustments.len() + rows.len() > 4 {
                        return Err(format!(
                            "Adding {} to {} exceeds four Curves layers. Remove a layer or replace all Curves.",
                            rows.len(),
                            next.adjustments.len()
                        ));
                    }
                    next.adjustments.extend(rows);
                    "Added Curves above the current layers"
                }
            }
        };
        next.validate()?;
        *plan = next;
        Ok(format!("{action} from {}.", source.title))
    }
}

pub(super) fn fields(ui: &mut Ui, plan: &mut Finish) -> Option<Result<String, String>> {
    let mut feedback = None;
    ui.label("Copy settings from tool JSON or edit each step below. Your package ID, title and version stay yours.");
    if ui.button("Reset all steps to Soft Proof").clicked() {
        feedback = Some(reset(plan));
    }

    ui.separator();
    ui.strong("1. Make a mask inside the selection");
    ui.small("Luminance follows brightness. Alpha follows opacity. The selection always limits coverage.");
    if ui.button("Replace matte from JSON…").clicked() {
        feedback = Import::Matte.pick(plan);
    }
    ui.horizontal_wrapped(|ui| {
        ui.radio_value(&mut plan.matte.source, Source::Luminance, "Luminance");
        ui.radio_value(&mut plan.matte.source, Source::Alpha, "Alpha");
    });
    matte_fields(ui, &mut plan.matte);
    if let Err(reason) = plan.matte.validate() {
        ui.colored_label(ui.visuals().error_fg_color, reason);
    }

    ui.separator();
    ui.strong("2. Retouch before Curves (optional)");
    if ui.button("Use retouch settings from JSON…").clicked() {
        feedback = Import::Retouch.pick(plan);
    }
    let mut enabled = plan.retouch.is_some();
    if ui.add_enabled(!plan.adjustments.is_empty(), egui::Checkbox::new(&mut enabled, "Add a tone and texture layer")).changed() {
        plan.retouch = enabled.then(Default::default);
    }
    if plan.adjustments.is_empty() {
        ui.label("This tool only retouches. Add a Curves layer before turning retouch off.");
    }
    if let Some(r) = &mut plan.retouch {
        ui.small("The mask controls where the repair appears. No brush strokes are needed.");
        retouch_fields(ui, r);
    }

    ui.separator();
    ui.strong(format!("3. Curves · {} of 4 · bottom to top", plan.adjustments.len()));
    ui.small("Edit Master for brightness or a color channel for tint. Raise Out above In to lift that level.");
    ui.horizontal_wrapped(|ui| {
        if ui.button("Replace all Curves from JSON…").clicked() {
            feedback = Import::Replace.pick(plan);
        }
        let room = plan.adjustments.len() < 4;
        if ui.add_enabled(room, egui::Button::new("Append Curves from JSON…")).clicked() {
            feedback = Import::Append.pick(plan);
        }
        if ui.add_enabled(room, egui::Button::new("Add midtone lift")).clicked() {
            plan.adjustments.push(Curves { master: vec![[0, 0], [128, 144], [255, 255]], ..Default::default() });
        }
    });
    edit_rows(ui, &mut plan.adjustments, plan.retouch.is_some());
    review(ui, plan);
    feedback
}

pub(super) fn edit_rows(ui: &mut Ui, rows: &mut Vec<Curves>, allow_empty: bool) {
    let count = rows.len();
    if count == 4 {
        ui.small("Four layers is the limit. Remove one to make room.");
    } else if count == 1 && !allow_empty {
        ui.small("Keep one Curves layer. Reset to straight lines to remove its color changes.");
    }
    let mut swap = None;
    let mut remove = None;
    for (i, curve) in rows.iter_mut().enumerate() {
        ui.push_id(("finish", i), |ui| {
            ui.strong(format!("Curves {}", i + 1));
            point_curves(ui, curve);
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled(i > 0, egui::Button::new("Move earlier")).clicked() {
                    swap = Some((i, i - 1));
                }
                if ui.add_enabled(i + 1 < count, egui::Button::new("Move later")).clicked() {
                    swap = Some((i, i + 1));
                }
                if ui.add_enabled(count > 1 || allow_empty, egui::Button::new("Remove layer")).clicked() {
                    remove = Some(i);
                }
                if ui.button("Reset to straight lines").clicked() {
                    *curve = Curves::default();
                }
            });
        });
    }
    if let Some(i) = remove {
        rows.remove(i);
    } else if let Some((a, b)) = swap {
        rows.swap(a, b);
    }
}

fn review(ui: &mut Ui, plan: &Finish) {
    ui.separator();
    ui.strong("PhotoCraft · review before saving");
    ui.label(format!("Reads selected pixels on the active layer and selection coverage. Mask source · {:?}", plan.matte.source));
    ui.label("Writes clipped layers above the source in one edit. Each gets a separate editable mask. The source and selection stay intact.");
    if let Ok(outputs) = plan.outputs() {
        for (i, output) in outputs.enumerate() {
            let name = match output {
                Output::Correction => "Tone and texture · raster".to_owned(),
                Output::Curves(index) => {
                    let c = &plan.adjustments[index];
                    format!("Curves {} · Master {:?} · R {:?} · G {:?} · B {:?}", index + 1, c.master, c.red, c.green, c.blue)
                }
            };
            ui.label(format!("{}. {name}", i + 1));
        }
    }
    ui.collapsing("Prepare the PhotoCraft document", |ui| {
        ui.label("Select visible pixels on one unlocked, unlinked, top-level 8-bit sRGB raster in a still RGB document. Use Normal with full opacity and fill, default blending, no masks, clipping or styles. Turn off proof colors and gamut warnings.");
        ui.label("If the mask misses all visible pixels, widen its range or try Alpha. PhotoCraft checks the composite during preview.");
        ui.label("Maximum canvas · 8192 per side and 16,777,216 pixels. Including new layers, keep at most 512 layers and 268,435,456 canvas pixels multiplied across layers.");
    });
}

#[cfg(test)]
mod tests;
