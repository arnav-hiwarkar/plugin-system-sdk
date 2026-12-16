use crate::document::Artifact;
use craft_plugin_review::{Control, ControlKind, ControlStyle, ControlView, Draft, Settings};
use eframe::egui::{self, Ui};

pub struct Editor {
    pub original: Draft,
    pub source: Vec<u8>,
    controls: Vec<Control>,
    selected: usize,
    detached: bool,
    designing: bool,
    reset_values: Vec<f32>,
}

pub enum Action {
    Stay,
    Preview(Draft),
    Save(Draft),
    Cancel,
}

pub fn defaults(ui: &mut Ui, draft: &Draft, controls: &[Control]) -> Result<Option<Draft>, String> {
    edit_defaults(ui, draft, controls, None)
}

fn edit_defaults(ui: &mut Ui, draft: &Draft, controls: &[Control], reset: Option<&[f32]>) -> Result<Option<Draft>, String> {
    let mut values: Vec<_> = controls.iter().map(|c| c.default).collect();
    let mut changed = false;
    if matches!(draft.settings, Settings::Dialogue { .. }) {
        for (index, (control, value)) in controls.iter().zip(&mut values).enumerate() {
            if Control::visible(controls, index, &[]) {
                changed |= craft_plugin_review::control_widget!(ui, control, value);
            }
        }
    } else {
        // The preview edits defaults themselves. Keep Reset bound to the values at entry.
        let mut baseline;
        let bindings = if let Some(original) = reset {
            baseline = controls.to_vec();
            for (c, v) in baseline.iter_mut().zip(original) {
                c.default = *v;
            }
            &baseline[..]
        } else {
            controls
        };
        changed = craft_plugin_review::control_panel!(ui, draft.id.as_str(), bindings, values.as_mut_slice());
    }
    if !changed {
        return Ok(None);
    }
    let mut next = draft.clone();
    for (index, (control, value)) in controls.iter().zip(values).enumerate() {
        if value != control.default {
            next.set_default(index, value)?;
        }
    }
    Ok(Some(next))
}

impl Editor {
    pub fn new(draft: &Draft, artifact: &Artifact) -> Self {
        Self {
            original: draft.clone(),
            source: artifact.source.clone(),
            controls: artifact.controls.clone(),
            selected: 0,
            detached: false,
            designing: true,
            reset_values: artifact.controls.iter().map(|c| c.default).collect(),
        }
    }

    pub fn for_preview(draft: &Draft, artifact: &Artifact) -> Result<Self, String> {
        if artifact.controls.is_empty() {
            return Err("This package has no scalar controls. Use --open to edit its operation or add controls.".into());
        }
        let mut editor = Self::new(draft, artifact);
        editor.designing = matches!(draft.settings, Settings::Dialogue { .. });
        Ok(editor)
    }

    pub fn edit(&mut self, ui: &mut Ui, draft: &Draft) -> Result<Action, String> {
        let visual = !matches!(draft.settings, Settings::Dialogue { .. });
        if visual {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.designing, false, "Try panel");
                ui.selectable_value(&mut self.designing, true, "Design controls");
            });
        } else {
            ui.heading("Control layout");
        }
        let mut save = false;
        let mut cancel = false;
        ui.horizontal_wrapped(|ui| {
            save = ui.button("Save layout").clicked();
            cancel = ui.button("Cancel").clicked();
            if visual && !ui.ctx().embed_viewports() {
                ui.toggle_value(&mut self.detached, "Separate preview window");
            }
        });
        if cancel {
            return Ok(Action::Cancel);
        }
        if save {
            let mut next = draft.clone();
            next.layout = self.controls.iter().filter(|c| c.style != ControlStyle::default()).map(|c| (c.label.clone(), c.style.clone())).collect();
            if next.layout != self.original.layout {
                next.api = if visual { craft_plugin_review::recipe::API } else { next.api.max([1, 28]) };
            }
            if Artifact::prepare(&next)?.source == self.source {
                return Ok(Action::Cancel);
            }
            return Ok(Action::Save(next));
        }
        if self.designing {
            if visual {
                ui.weak("API 1.36 · V16 visual editors. Save layout keeps all styles and preview defaults in one undo step.");
            } else {
                ui.weak("Dialogue uses its native form. Edit headings, guidance and visibility here.");
            }
            ui.horizontal_wrapped(|ui| {
                for (i, c) in self.controls.iter().enumerate() {
                    ui.selectable_value(&mut self.selected, i, c.label.as_str());
                }
            });
            ui.group(|ui| {
                ui.push_id(self.selected, |ui| fields(ui, &mut self.controls, self.selected, visual));
            });
        }
        if !visual {
            return Ok(Action::Stay);
        }
        let reset = ui.button("Restore original defaults").on_hover_text("Keep your layout and reset the preview values").clicked();
        let next = if self.detached {
            ui.ctx().show_viewport_immediate(
                egui::ViewportId::from_hash_of("studio-panel-preview"),
                egui::ViewportBuilder::default()
                    .with_title(format!("Panel preview · {}", draft.id))
                    .with_inner_size([440.0, 540.0])
                    .with_min_inner_size([300.0, 220.0]),
                |ui, _| {
                    egui::CentralPanel::default()
                        .show(ui, |ui| {
                            if ui.input(|i| i.viewport().close_requested()) || ui.button("Dock preview").clicked() {
                                self.detached = false;
                                ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
                                return Ok(None);
                            }
                            egui::ScrollArea::vertical().show(ui, |ui| self.preview(ui, draft)).inner
                        })
                        .inner
                },
            )?
        } else {
            self.preview(ui, draft)?
        };
        let next = match next {
            _ if reset => self.original.clone(),
            Some(next) => next,
            None => return Ok(Action::Stay),
        };
        let updated = next.recipe()?.controls()?;
        for (c, value) in self.controls.iter_mut().zip(updated) {
            c.default = value.default;
        }
        Ok(Action::Preview(next))
    }

    fn preview(&self, ui: &mut Ui, draft: &Draft) -> Result<Option<Draft>, String> {
        ui.separator();
        ui.strong("Panel preview");
        ui.weak("Adjust the package defaults here. Cancel restores the original layout and values.");
        edit_defaults(ui, draft, &self.controls, Some(&self.reset_values))
    }
}

fn fields(ui: &mut Ui, controls: &mut [Control], index: usize, visual: bool) {
    let Some(c) = controls.get(index).cloned() else { return };
    let mut style = c.style.clone();
    ui.horizontal_wrapped(|ui| {
        ui.strong(c.label.as_str());
        if !Control::visible(controls, index, &[]) {
            ui.label("Hidden by the current defaults");
        }
        if ui.button("Clear fields").clicked() {
            style = ControlStyle::default();
        }
    });
    if visual {
        design(ui, controls, index, &c, &mut style);
    }
    ui.add(egui::TextEdit::singleline(&mut style.section).hint_text("Section heading").char_limit(32));
    ui.add(egui::TextEdit::singleline(&mut style.hint).hint_text("Artist guidance").char_limit(120));
    if c.kind.is_continuous() && c.min > 0.0 {
        ui.checkbox(&mut style.logarithmic, "Logarithmic slider");
    }
    if visual {
        panel_tools(ui, &c, &mut style);
    }
    let drivers = controls.iter().take(index).filter(|v| matches!(v.kind, ControlKind::Toggle | ControlKind::Choice(_)));
    egui::ComboBox::from_label("Show this control")
        .selected_text(style.when.as_ref().map_or("Always".to_string(), |rule| format!("{} = {}", rule.control, rule.equals)))
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut style.when, None, "Always");
            for driver in drivers {
                let choices = match &driver.kind {
                    ControlKind::Choice(values) => values.clone(),
                    _ => vec!["Off".into(), "On".into()],
                };
                for (i, name) in choices.iter().enumerate() {
                    let condition = craft_plugin_review::Condition { control: driver.label.clone(), equals: i as u8 };
                    ui.selectable_value(&mut style.when, Some(condition), format!("{} · {name}", driver.label));
                }
            }
        });
    ui.weak("Hidden controls keep their values. Use the same switch in the program to bypass their effect.");
    controls[index].style = style;
}

fn design(ui: &mut Ui, controls: &[Control], index: usize, c: &Control, style: &mut ControlStyle) {
    use ControlView::*;
    ui.horizontal_wrapped(|ui| {
        ui.label("Display");
        ui.selectable_value(&mut style.view, Auto, "Automatic");
        match &c.kind {
            ControlKind::Continuous => {
                ui.selectable_value(&mut style.view, Dial, "Dial");
                ui.selectable_value(&mut style.view, Meter, "Meter");
                let pair = Control::points(controls).into_iter().find(|p| p.x == index);
                ui.add_enabled_ui(pair.is_some(), |ui| {
                    ui.selectable_value(&mut style.view, Pad, "Pad")
                        .on_disabled_hover_text("Start on Name X with a matching Name Y. Both need a 0–1 range.");
                });
                let four =
                    controls.get(index..index + 4).filter(|items| items.iter().all(|v| v.kind.is_continuous() && v.min == 0.0 && v.max == 1.0));
                ui.add_enabled_ui(four.is_some(), |ui| {
                    ui.selectable_value(&mut style.view, Curve, "Curve")
                        .on_disabled_hover_text("Start on the first of four consecutive 0–1 sliders.");
                });
                if style.view == Pad
                    && let Some(p) = pair
                {
                    ui.label(format!("Also edits {} Y", p.label));
                }
                if style.view == Curve
                    && let Some(items) = four
                {
                    ui.label(format!("Curve points · {}", items.iter().map(|v| v.label.as_str()).collect::<Vec<_>>().join(", ")));
                }
            }
            ControlKind::Toggle => {
                ui.selectable_value(&mut style.view, Button, "Button");
            }
            ControlKind::Choice(_) => {
                if ui.selectable_value(&mut style.view, Segments, "Segments").clicked() {
                    style.inline = false;
                }
            }
            ControlKind::Integer => {}
        }
    });
    name(ui, "Tab", &mut style.tab, controls.iter().map(|v| v.style.tab.as_str()));
    name(ui, "Group", &mut style.group, controls.iter().filter(|v| v.style.tab == style.tab).map(|v| v.style.group.as_str()));
    ui.checkbox(&mut style.compact, "Pair adjacent compact controls in two columns");
}

fn name<'a>(ui: &mut Ui, label: &str, text: &mut String, names: impl Iterator<Item = &'a str>) {
    ui.horizontal_wrapped(|ui| {
        let id = ui.label(label).id;
        ui.add(egui::TextEdit::singleline(text).desired_width(146.0).hint_text("Optional name").char_limit(32)).labelled_by(id);
        let existing: std::collections::BTreeSet<_> = names.filter(|v| !v.is_empty()).collect();
        if !existing.is_empty() {
            ui.menu_button(format!("Use existing {}", label.to_lowercase()), |ui| {
                for value in existing {
                    if ui.button(value).clicked() {
                        *text = value.to_owned();
                        ui.close();
                    }
                }
            });
        }
    });
}

fn panel_tools(ui: &mut Ui, c: &Control, style: &mut ControlStyle) {
    use craft_plugin_review::PanelStop;
    match &c.kind {
        ControlKind::Choice(_) => {
            if style.view == ControlView::Auto {
                ui.checkbox(&mut style.inline, "Show all choices as buttons");
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use craft_plugin_review::{Adapter, Review};
    #[test]
    fn host_panel_preserves_trailing_color_bindings() {
        for data in [
            include_bytes!("../../examples/recipes/Chromapath.craftplugin").as_slice(),
            include_bytes!("../../examples/recipes/ColorDeck.craftplugin").as_slice(),
        ] {
            let mut review = Review::default();
            review.import(data).unwrap();
            let offer = review.offer_for(Adapter::EffectLayerV16).unwrap();
            let mut values = offer.defaults();
            values.extend_from_slice(&[0.125, 0.5, 0.75]);
            let before = values.clone();
            let ctx = egui::Context::default();
            let mut output = ctx.run_ui(Default::default(), |ui| {
                let start = ui.cursor().min.y;
                assert!(!craft_plugin_review::control_panel!(ui, "mixed", &offer.controls, &mut values));
                assert!(ui.cursor().min.y - start > 60.0);
            });
            output.textures_delta.clear();
            assert_eq!(values, before);
        }
    }

    #[test]
    fn dragging_a_pad_changes_only_its_xy_pair_and_disabled_previews_ignore_input() {
        use craft_plugin_review::{Adapter, Review};
        use egui::{Event, PointerButton, RawInput, pos2};
        let mut review = Review::default();
        review.import(include_bytes!("../../examples/recipes/Chromapath.craftplugin")).unwrap();
        let offer = review.offer_for(Adapter::EffectLayerV16).unwrap();
        let index = offer.controls.iter().position(|c| c.label == "Tint X").unwrap();
        let other = index + 1;
        assert_eq!(offer.controls[other].label, "Tint Y");
        let before = offer.defaults();
        for disabled in [true, false] {
            let mut values = before.clone();
            let ctx = egui::Context::default();
            let click = |pressed, pos| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
            let start = pos2(75., 60.);
            let stop = pos2(170., 120.);
            let mut changed = false;
            for events in [vec![], vec![Event::PointerMoved(start), click(true, start)], vec![Event::PointerMoved(stop)], vec![click(false, stop)]] {
                let mut output = ctx.run_ui(RawInput { events, ..Default::default() }, |ui| {
                    if disabled {
                        ui.disable();
                    }
                    changed |= craft_plugin_review::control_canvas!(ui, ControlView::Pad, &offer.controls, &mut values, index, Some(other));
                });
                output.textures_delta.clear();
            }
            assert_eq!(changed, !disabled);
            for i in 0..values.len() {
                if !disabled && [index, other].contains(&i) {
                    assert_ne!(values[i], before[i]);
                } else {
                    assert_eq!(values[i], before[i]);
                }
            }
        }
    }
}
