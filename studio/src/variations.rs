use craft_plugin_review::{Draft, Variation, glow::MAX_PACKAGE_BYTES};
use eframe::egui::{self, Ui};

fn from_source(draft: &Draft, name: &str) -> Result<Option<Draft>, String> {
    let Some(path) = rfd::FileDialog::new().add_filter("Editable source", &["json"]).pick_file() else { return Ok(None) };
    let data = craft_ext::bounded(&path, MAX_PACKAGE_BYTES).map_err(|e| e.to_string())?;
    draft.with_variation(name, &Draft::read(&data)?).map(Some)
}

pub fn edit(ui: &mut Ui, draft: &mut Draft, name: &mut String, notice: &mut Option<Result<String, String>>) -> bool {
    let mut change = None;
    ui.collapsing("Variations", |ui| {
        ui.label(format!("{} of {} saved", draft.variations.len(), Variation::LIMIT));
        ui.weak("Capture all package sliders and colors. Use sets the current defaults. Update saves the current values over a choice.");
        ui.add(egui::TextEdit::singleline(name).hint_text("Variation name").char_limit(32));
        let mut captured = false;
        ui.add_enabled_ui(!name.trim().is_empty() && draft.variations.len() < Variation::LIMIT, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Capture").clicked() {
                    change = Some(draft.with_variation(name.trim(), draft));
                    captured = true;
                }
                if ui.button("From source…").on_hover_text("Borrow matching control defaults from another JSON source.").clicked() {
                    change = from_source(draft, name.trim()).transpose();
                    captured = true;
                }
            });
        });
        egui::Grid::new("variation-list").num_columns(4).show(ui, |ui| {
            for v in &draft.variations {
                ui.label(v.name.as_str());
                if ui.button("Use").clicked() {
                    change = Some(draft.use_variation(&v.name));
                }
                if ui.button("Update").clicked() {
                    change = Some(draft.update_variation(&v.name));
                }
                if ui.button("Remove").clicked() {
                    change = Some(draft.without_variation(&v.name));
                }
                ui.end_row();
            }
        });
        if captured && matches!(change, Some(Ok(_))) {
            name.clear();
        }
    });
    match change {
        None => false,
        Some(Err(e)) => {
            *notice = Some(Err(e));
            false
        }
        Some(Ok(next)) => {
            *draft = next;
            *notice = None;
            true
        }
    }
}
