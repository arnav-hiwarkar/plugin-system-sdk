use crate::sample::View;
use craft_brush_pack::{BrushSpec, MAX_BRUSHES, PackFile};
use craft_plugin_review::{Draft, glow::MAX_PACKAGE_BYTES, recipe::Recipe};
use eframe::egui::{self, Ui};
use rfd::FileDialog;

fn error(e: craft_brush_pack::Refusal) -> String {
    format!("Brush pack refused. {e:?}")
}

fn open() -> Result<Option<PackFile>, String> {
    let Some(path) = FileDialog::new().add_filter("Brush pack or Craft package", &["json", "craftplugin"]).pick_file() else { return Ok(None) };
    let bytes = craft_ext::bounded(&path, MAX_PACKAGE_BYTES).map_err(|e| e.to_string())?;
    Recipe::brush_source(&bytes).map(Some)
}

fn save(file: &PackFile) -> Result<Option<String>, String> {
    let bytes = file.source().map_err(error)?;
    let Some(path) = FileDialog::new().add_filter("Brush pack or Craft package", &["json", "craftplugin"]).set_file_name("brushes.json").save_file()
    else {
        return Ok(None);
    };
    if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("json")) {
        return Err("Choose a JSON destination.".into());
    }
    craft_ext::publish(&path, &bytes, false).map_err(|e| e.to_string())?;
    Ok(Some(format!("Saved {}", path.display())))
}

fn attach(draft: &mut Draft, view: &mut View, pack: Option<PackFile>) {
    draft.brushes = pack;
    draft.api = craft_plugin_review::recipe::API;
    view.brush = 0;
    view.paint = draft.brushes.is_some();
}

pub fn edit(ui: &mut Ui, draft: &mut Draft, view: &mut View, notice: &mut Option<Result<String, String>>) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        let replace = ui.button(if draft.brushes.is_some() { "Replace brushes…" } else { "Import brushes…" }).clicked();
        let append = draft.brushes.is_some() && ui.button("Append brushes…").clicked();
        if replace || append {
            match open() {
                Ok(Some(pack)) => {
                    let (pack, first) = if let Some(current) = draft.brushes.as_ref().filter(|_| append) {
                        match current.combined(&pack) {
                            Ok(merged) => (merged, current.brushes.len()),
                            Err(e) => {
                                *notice = Some(Err(error(e)));
                                return;
                            }
                        }
                    } else {
                        (pack, 0)
                    };
                    attach(draft, view, Some(pack));
                    view.brush = first;
                    changed = true;
                }
                Ok(None) => {}
                Err(e) => *notice = Some(Err(e)),
            }
        }
        if let Some(file) = draft.brushes.as_ref() {
            if ui.button("Save brushes…").clicked() {
                match save(file) {
                    Ok(Some(path)) => *notice = Some(Ok(path)),
                    Ok(None) => {}
                    Err(e) => *notice = Some(Err(e)),
                }
            }
            if ui.button("Detach").clicked() {
                attach(draft, view, None);
                changed = true;
            }
        } else if ui.button("New brush pack").clicked() {
            match PackFile::new("My brushes", vec![BrushSpec::round("Round", 8.0)]) {
                Ok(pack) => {
                    attach(draft, view, Some(pack));
                    changed = true;
                }
                Err(e) => *notice = Some(Err(error(e))),
            }
        }
    });
    let beacon = matches!(draft.settings, craft_plugin_review::Settings::Beacon { .. });
    let Some(file) = draft.brushes.as_mut() else {
        ui.weak("Uses the editor’s built-in brushes.");
        return changed;
    };
    ui.horizontal(|ui| {
        ui.label("Pack name");
        changed |= ui.add(egui::TextEdit::singleline(&mut file.name).char_limit(48)).changed();
    });
    ui.horizontal_wrapped(|ui| {
        if ui.add_enabled(file.brushes.len() < MAX_BRUSHES, egui::Button::new("Duplicate preset")).clicked()
            && let Some(mut copy) = file.brushes.get(view.brush).cloned()
        {
            if let Some(name) = (1..=MAX_BRUSHES).map(|n| format!("Brush {n}")).find(|name| file.brushes.iter().all(|b| b.name != *name)) {
                copy.name = name;
                view.brush = file.brushes.len();
                file.brushes.push(copy);
                changed = true;
            }
        }
        if ui.add_enabled(file.brushes.len() > 1, egui::Button::new("Remove preset")).clicked() && view.brush < file.brushes.len() {
            file.brushes.remove(view.brush);
            file.update_pressure();
            view.brush = view.brush.min(file.brushes.len() - 1);
            changed = true;
        }
        if ui.add_enabled(view.brush > 0, egui::Button::new("Make first")).clicked() && view.brush < file.brushes.len() {
            file.brushes.swap(0, view.brush);
            view.brush = 0;
            changed = true;
        }
    });
    let Some(spec) = file.brushes.get_mut(view.brush) else { return changed };
    ui.horizontal(|ui| {
        ui.label("Preset");
        changed |= ui.add(egui::TextEdit::singleline(&mut spec.name).char_limit(48)).changed();
    });
    changed |= ui.add(egui::Slider::new(&mut spec.radius, 0.5..=64.0).text("Radius px")).changed();
    changed |= ui.add(egui::Slider::new(&mut spec.spacing, 0.05..=2.0).text("Spacing")).changed();
    let pressure = (spec.pressure_size, spec.pressure_flow);
    for (name, parameter) in [
        ("Hardness", &mut spec.hardness),
        ("Flow", &mut spec.flow),
        ("Pressure size", &mut spec.pressure_size),
        ("Pressure flow", &mut spec.pressure_flow),
    ] {
        changed |= ui.add(egui::Slider::new(parameter, 0.0..=1.0).text(name)).changed();
    }
    if pressure != (spec.pressure_size, spec.pressure_flow) {
        file.update_pressure();
    }
    if file.uses_pressure() {
        if beacon {
            ui.colored_label(ui.visuals().error_fg_color, "EffectCraft needs a fixed-pressure pack. Bake a copy before exporting for that editor.");
        }
        if ui
            .button(format!("Bake all presets at {:.0}% pressure", view.pressure * 100.0))
            .on_hover_text("Use the current sample pressure for size and flow, then remove pressure input. Undo edit restores the dynamic pack.")
            .clicked()
        {
            match file.fixed_pressure(view.pressure) {
                Ok(fixed) => {
                    *file = fixed;
                    changed = true;
                }
                Err(e) => *notice = Some(Err(error(e))),
            }
        }
    }
    ui.weak(if file.uses_pressure() { "Requires mask painting and pen pressure." } else { "Requires mask painting. No pressure input." });
    ui.weak("Select a preset in the sample. The first preset is the editor default.");
    changed
}
