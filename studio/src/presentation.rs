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
            if !matches!(draft.settings, craft_plugin_review::Settings::Dialogue { .. }) {
                panel_tools(ui, c, style);
            } else {
                ui.weak("Dialogue supports headings, guidance and visibility rules. Its native form has no quick buttons.");
            }
            let drivers = controls
                .iter()
                .take_while(|v| v.label != c.label)
                .filter(|v| matches!(v.kind, craft_plugin_review::ControlKind::Toggle | craft_plugin_review::ControlKind::Choice(_)));
            egui::ComboBox::from_label("Show this control")
                .selected_text(style.when.as_ref().map_or("Always".to_string(), |rule| format!("{} = {}", rule.control, rule.equals)))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut style.when, None, "Always");
                    for driver in drivers {
                        let choices = match &driver.kind {
                            craft_plugin_review::ControlKind::Choice(values) => values.clone(),
                            _ => vec!["Off".into(), "On".into()],
                        };
                        for (i, name) in choices.iter().enumerate() {
                            let condition = craft_plugin_review::Condition { control: driver.label.clone(), equals: i as u8 };
                            ui.selectable_value(&mut style.when, Some(condition), format!("{} · {name}", driver.label));
                        }
                    }
                });
            ui.weak("Hidden controls keep their values. Use the same switch in the program to bypass their effect.");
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

fn panel_tools(ui: &mut Ui, c: &Control, style: &mut ControlStyle) {
    use craft_plugin_review::{ControlKind, PanelStop};
    match &c.kind {
        ControlKind::Choice(_) => {
            ui.checkbox(&mut style.inline, "Show all choices as buttons");
            return;
        }
        ControlKind::Toggle => return,
        _ => {}
    }
    let integer = matches!(c.kind, ControlKind::Integer);
    let step = if integer { 1.0 } else { (c.max - c.min) / 100.0 };
    ui.add(egui::TextEdit::singleline(&mut style.unit).hint_text("Display unit").char_limit(10));
    let mut nudges = style.nudge.is_some();
    if ui.checkbox(&mut nudges, "Show decrease and increase buttons").changed() {
        style.nudge = nudges.then_some(step);
    }
    if let Some(n) = &mut style.nudge {
        let min = if integer { 1.0 } else { f32::MIN_POSITIVE.min(step) };
        if step > 0.0 && c.max - c.min >= min {
            ui.add(egui::DragValue::new(n).speed(step).range(min..=c.max - c.min).prefix("Increment "));
            if integer {
                *n = n.round();
            }
        }
    }
    let mut remove = None;
    for (i, stop) in style.stops.iter_mut().enumerate() {
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::TextEdit::singleline(&mut stop.label).desired_width(100.0).char_limit(32).hint_text("Button name"));
            ui.add(egui::DragValue::new(&mut stop.value).speed(step).range(c.min..=c.max));
            if integer {
                stop.value = stop.value.round();
            }
            if ui.small_button("Remove").clicked() {
                remove = Some(i);
            }
        });
    }
    if let Some(i) = remove {
        style.stops.remove(i);
    }
    if ui.add_enabled(style.stops.len() < 6, egui::Button::new("Add named value")).clicked() {
        style.stops.push(PanelStop { label: String::new(), value: c.default });
    }
}
