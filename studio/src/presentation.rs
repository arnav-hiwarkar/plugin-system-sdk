use craft_plugin_review::{Control, ControlStyle, Draft};
use eframe::egui::{self, Ui};

#[derive(Default)]
pub struct Editor {
    active: Option<(Control, ControlStyle)>,
}

impl Editor {
    pub fn edit(&mut self, ui: &mut Ui, draft: &mut Draft, controls: &[Control], notice: &mut Option<Result<String, String>>) -> bool {
        if controls.is_empty() {
            self.active = None;
            return false;
        }
        if self.active.as_ref().is_some_and(|(c, _)| !controls.contains(c)) {
            self.active = None;
        }
        let mut changed = false;
        ui.collapsing("Control layout", |ui| {
            ui.weak("Choose a control to begin a section, add guidance or change its scale.");
            ui.horizontal_wrapped(|ui| {
                for c in controls {
                    let selected = self.active.as_ref().is_some_and(|(v, _)| c == v);
                    if ui.selectable_label(selected, c.label.as_str()).clicked() && !selected {
                        self.active = Some((c.clone(), c.style.clone()));
                    }
                }
            });
            let Some((c, style)) = &mut self.active else {
                return;
            };
            ui.label(format!("Before {}", c.label));
            ui.add(egui::TextEdit::singleline(&mut style.section).hint_text("Section heading").char_limit(32));
            ui.add(egui::TextEdit::singleline(&mut style.hint).hint_text("Artist guidance").char_limit(120));
            if c.kind.is_continuous() && c.min > 0.0 {
                ui.checkbox(&mut style.logarithmic, "Logarithmic slider");
            }
            let mut close = false;
            ui.horizontal_wrapped(|ui| {
                if ui.button("Clear fields").clicked() {
                    *style = ControlStyle::default();
                }
                if ui.button("Save layout").clicked() {
                    match draft.with_style(&c.label, style.clone()) {
                        Ok(next) => {
                            *draft = next;
                            changed = true;
                            close = true;
                        }
                        Err(e) => *notice = Some(Err(e)),
                    }
                }
                close |= ui.button("Cancel").clicked();
            });
            if close {
                self.active = None;
            }
        });
        changed
    }
}
