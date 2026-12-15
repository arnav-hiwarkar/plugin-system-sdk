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

pub struct Pair {
    from: usize,
    to: usize,
    driver: craft_plugin_review::Transition,
}

impl Default for Pair {
    fn default() -> Self {
        Self { from: 0, to: 1, driver: Default::default() }
    }
}

impl Pair {
    /// The workspace owns the original choices for the lifetime of the block edit.
    pub fn requested(&mut self, ui: &mut Ui, draft: &Draft) -> bool {
        use craft_plugin_review::Transition;
        let choices = &draft.variations;
        if choices.len() < 2 {
            return false;
        }
        let mut apply = false;
        ui.collapsing("Transition between variations", |ui| {
            for (title, index) in [("From", &mut self.from), ("To", &mut self.to)] {
                egui::ComboBox::from_label(title).selected_text(choices[*index].name.as_str()).show_ui(ui, |ui| {
                    for (i, v) in choices.iter().enumerate() {
                        ui.selectable_value(index, i, v.name.as_str());
                    }
                });
            }
            let input = Transition::input(draft.settings.operation());
            ui.radio_value(&mut self.driver, Transition::Slider, "One slider");
            ui.radio_value(&mut self.driver, Transition::Linear, format!("Linear by {input}"));
            ui.radio_value(&mut self.driver, Transition::Smooth, format!("Ease by {input} with start and end controls"));
            ui.weak("Turns differing controls into editable endpoints. Keep program removes the saved variations. Cancel restores them.");
            apply = ui.add_enabled(self.from != self.to, egui::Button::new("Preview transition")).clicked();
        });
        apply
    }

    pub fn build(&self, draft: Draft, choices: &[Variation]) -> Result<Vec<craft_plugin_review::Block>, String> {
        draft.transition(&choices[self.from].name, &choices[self.to].name, self.driver)?.blocks()
    }
}
