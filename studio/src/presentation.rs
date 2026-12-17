mod layout;
mod reuse;
use crate::document::Artifact;
use craft_plugin_review::{Control, ControlKind, ControlStyle, ControlView, Draft, Settings};
use eframe::egui::{self, Ui};
pub(crate) use layout::{Layout, Region};

pub struct Editor {
    pub original: Draft,
    pub source: Vec<u8>,
    pub(crate) controls: Vec<Control>,
    proposal: Option<reuse::Proposal>,
    review_error: Option<String>,
    undo: std::collections::VecDeque<Vec<ControlStyle>>,
    redo: Vec<Vec<ControlStyle>>,
    selected: usize,
    detached: bool,
    pub(crate) layout: Layout,
    inspect_window: bool,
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

pub(crate) fn edit_defaults(ui: &mut Ui, draft: &Draft, controls: &[Control], reset: Option<&[f32]>) -> Result<Option<Draft>, String> {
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
            proposal: None,
            review_error: None,
            undo: Default::default(),
            redo: Vec::new(),
            detached: false,
            layout: Layout::default(),
            inspect_window: false,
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

    pub fn changed_styles(&self) -> usize {
        self.controls
            .iter()
            .filter(|c| self.original.layout.get(&c.label).map_or_else(|| c.style != ControlStyle::default(), |old| old != &c.style))
            .count()
    }

    pub fn changed_values(&self) -> usize {
        self.controls.iter().zip(&self.reset_values).filter(|(control, value)| control.default != **value).count()
    }

    pub fn dirty(&self) -> bool {
        self.reviewing() || self.changed_styles() != 0 || self.changed_values() != 0
    }

    pub fn reviewing(&self) -> bool {
        self.proposal.is_some()
    }

    pub fn position(&self) -> (bool, bool, usize) {
        (self.designing, self.detached, self.selected)
    }

    pub fn resume(draft: &Draft, artifact: &Artifact, (designing, detached, selected): (bool, bool, usize)) -> Result<Self, String> {
        let mut editor = Self::for_preview(draft, artifact)?;
        if selected >= editor.controls.len() || (editor.designing && (detached || !designing)) {
            return Err("Invalid panel selection for this recipe.".into());
        }
        editor.designing = designing;
        editor.detached = detached;
        editor.selected = selected;
        Ok(editor)
    }

    pub fn candidate(&self, draft: &Draft, controls: &[Control]) -> Result<Draft, String> {
        let mut next = draft.clone();
        next.layout = controls.iter().filter(|c| c.style != ControlStyle::default()).map(|c| (c.label.clone(), c.style.clone())).collect();
        if next.layout != self.original.layout {
            next.api = if matches!(draft.settings, Settings::Dialogue { .. }) { next.api.max([1, 28]) } else { craft_plugin_review::recipe::API };
        }
        next.recipe()?;
        Ok(next)
    }

    fn styles(&self) -> Vec<ControlStyle> {
        self.controls.iter().map(|c| c.style.clone()).collect()
    }

    fn record(&mut self, previous: Vec<ControlStyle>) {
        if previous.iter().eq(self.controls.iter().map(|c| &c.style)) {
            return;
        }
        if self.undo.len() == 32 {
            self.undo.pop_front();
        }
        self.undo.push_back(previous);
        self.redo.clear();
    }

    fn restore(&mut self, forward: bool) {
        let Some(styles) = (if forward { self.redo.pop() } else { self.undo.pop_back() }) else {
            return;
        };
        let current = self.styles();
        if forward {
            self.undo.push_back(current);
        } else {
            self.redo.push(current);
        }
        for (c, style) in self.controls.iter_mut().zip(styles) {
            c.style = style;
        }
    }

    pub fn toolbar(&mut self, ui: &mut Ui, draft: &Draft) -> Result<Action, String> {
        let visual = !matches!(draft.settings, Settings::Dialogue { .. });
        if ui.ctx().embed_viewports() {
            self.detached = false;
        }
        let mut switched = false;
        if visual && self.proposal.is_none() && !ui.ctx().text_edit_focused() {
            ui.ctx().input_mut(|input| {
                if input.consume_key(egui::Modifiers::COMMAND, egui::Key::Num1) {
                    self.designing = true;
                    switched = true;
                }
                if input.consume_key(egui::Modifiers::COMMAND, egui::Key::Num2) {
                    self.designing = false;
                    switched = true;
                }
            });
        }
        let mut save = false;
        let mut cancel = false;
        let mut reuse = false;
        ui.horizontal_wrapped(|ui| {
            if visual {
                ui.add_enabled_ui(self.proposal.is_none(), |ui| {
                    let design = ui.selectable_value(&mut self.designing, true, "Design controls").on_hover_text("Design controls · Cmd/Ctrl+1");
                    let preview = ui.selectable_value(&mut self.designing, false, "Try panel").on_hover_text("Try panel · Cmd/Ctrl+2");
                    if switched {
                        if self.designing {
                            design.request_focus();
                        } else {
                            preview.request_focus();
                        }
                    }
                });
                window_buttons(ui, preview_id(), &mut self.detached);
            } else {
                ui.strong("Dialogue form");
            }
            ui.separator();
            reuse = ui
                .add_enabled(self.proposal.is_none(), egui::Button::new("Reuse layout…"))
                .on_hover_text("Review styles from a JSON recipe or .craftplugin")
                .clicked();
            if ui.add_enabled(self.proposal.is_none() && !self.undo.is_empty(), egui::Button::new("Undo style")).clicked() {
                self.restore(false);
            }
            if ui.add_enabled(self.proposal.is_none() && !self.redo.is_empty(), egui::Button::new("Redo style")).clicked() {
                self.restore(true);
            }
            save = ui
                .add_enabled(self.proposal.is_none(), egui::Button::new("Save layout"))
                .on_hover_text("Keep styles and defaults in the draft as one undo step")
                .clicked();
            cancel = ui.button("Cancel").on_hover_text("Discard all changes since opening the panel").clicked();
        });
        if cancel {
            return Ok(Action::Cancel);
        }
        if reuse {
            self.review_error = None;
            self.proposal = reuse::Proposal::open(&self.controls)?;
            if self.proposal.is_some() {
                self.designing = true;
            }
        }
        if save {
            let next = self.candidate(draft, &self.controls)?;
            if Artifact::prepare(&next)?.source == self.source {
                return Ok(Action::Cancel);
            }
            return Ok(Action::Save(next));
        }
        Ok(Action::Stay)
    }

    fn review(&mut self, ui: &mut Ui, draft: &Draft) {
        let Some(plan) = &mut self.proposal else {
            return;
        };
        if plan.review(ui, &self.controls) {
            self.review_error = None;
        }
        let proposed = plan.proposed(&self.controls);
        let mut apply = false;
        let mut back = false;
        ui.horizontal_wrapped(|ui| {
            apply = ui.add_enabled(proposed.is_ok(), egui::Button::new("Apply selected styles")).clicked();
            back = ui.button("Discard proposal").clicked();
        });
        if back {
            self.proposal = None;
            return;
        }
        match proposed {
            Err(e) => {
                ui.label(e);
            }
            Ok(controls) if apply => match self.candidate(draft, &controls).and_then(|d| Artifact::prepare(&d)) {
                Err(e) => {
                    self.review_error = Some(e);
                }
                Ok(_) => {
                    let previous = self.styles();
                    self.review_error = None;
                    self.controls = controls;
                    self.record(previous);
                    self.proposal = None;
                    ui.ctx().request_repaint();
                }
            },
            _ => {}
        }
        if let Some(e) = &self.review_error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
    }

    fn inspector(&mut self, ui: &mut Ui, visual: bool) {
        let count = self.controls.len();
        if count == 0 {
            return;
        }
        let mut step = 0;
        if !ui.ctx().text_edit_focused() {
            ui.ctx().input_mut(|input| {
                if input.consume_key(egui::Modifiers::COMMAND, egui::Key::OpenBracket) {
                    step = -1;
                } else if input.consume_key(egui::Modifiers::COMMAND, egui::Key::CloseBracket) {
                    step = 1;
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("Previous control").on_hover_text("Cmd/Ctrl + [").clicked() {
                step = -1;
            }
            if ui.button("Next control").on_hover_text("Cmd/Ctrl + ]").clicked() {
                step = 1;
            }
            if step != 0 {
                self.selected = if step < 0 { self.selected + count - 1 } else { self.selected + 1 } % count;
            }
            ui.label(format!("{} of {count}", self.selected + 1));
        });
        ui.horizontal_wrapped(|ui| {
            for (i, c) in self.controls.iter().enumerate() {
                let response = ui.selectable_value(&mut self.selected, i, c.label.as_str());
                if step != 0 && i == self.selected {
                    response.request_focus();
                    response.scroll_to_me(None);
                }
            }
        });
        let previous = self.styles();
        ui.group(|ui| {
            ui.push_id(self.selected, |ui| {
                let selected = &mut self.controls[self.selected];
                let original = self.original.layout.get(&selected.label).cloned().unwrap_or_default();
                if ui
                    .add_enabled(selected.style != original, egui::Button::new("Restore this style"))
                    .on_hover_text("Return this control to its entry style. Keep its trial value.")
                    .clicked()
                {
                    selected.style = original;
                }
                fields(ui, &mut self.controls, self.selected, visual);
            });
        });
        self.record(previous);
    }

    pub fn edit(
        &mut self,
        ui: &mut Ui,
        draft: &Draft,
        sample: &mut crate::preview::Preview,
        view: &mut crate::sample::View,
    ) -> Result<Action, String> {
        let visual = !matches!(draft.settings, Settings::Dialogue { .. });
        if self.proposal.is_some() {
            self.review(ui, draft);
        } else if self.designing {
            if visual {
                ui.strong("Control layout");
                ui.weak("Choose a control to edit. Save layout keeps all styles and preview defaults in one undo step.");
            } else {
                ui.weak("Dialogue uses its native form. Edit headings, guidance and visibility here.");
            }
            self.inspector(ui, visual);
        }
        if !visual {
            return Ok(Action::Stay);
        }
        let mut reset = ui.button("Restore original defaults").on_hover_text("Keep your layout and reset the preview values").clicked();
        if self.proposal.is_none() {
            ui.collapsing("Review changes and hidden controls", |ui| {
                let mut listed = false;
                for (i, (c, initial)) in self.controls.iter().zip(&self.reset_values).enumerate() {
                    if c.default != *initial {
                        listed = true;
                        ui.label(format!("{}   {} → {}", c.label, initial, c.default));
                    }
                    if let Some(hint) = visibility_hint(&self.controls, i) {
                        listed = true;
                        ui.label(hint);
                    }
                }
                if !listed {
                    ui.label("All controls are available at their original values. Clear Find or switch tabs to see more.");
                }
            });
        }
        if self.detached && !self.designing {
            ui.heading("Preview in separate window");
            ui.label("Use Show window to bring it forward or Dock preview to return it here.");
        }
        let next = if self.detached {
            let mut result = Ok(None);
            let mut detached = true;
            window(ui, preview_id(), &format!("Panel preview · {}", draft.id), &mut detached, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Design in Studio").clicked() {
                        self.designing = true;
                        focus_studio(ui);
                    }
                    reset |= ui.button("Restore original defaults").clicked();
                });
                self.layout.choose(ui);
                self.layout.show(ui, |ui, region| match region {
                    Region::Sample => sample.show(ui, view),
                    Region::Controls if self.proposal.is_some() => {
                        ui.label("Finish reviewing the layout in Studio to resume the trial.");
                    }
                    Region::Controls => {
                        ui.checkbox(&mut self.inspect_window, "Edit styles here");
                        if self.inspect_window {
                            self.inspector(ui, true);
                        }
                        result = self.preview(ui, draft);
                    }
                });
            });
            self.detached = detached;
            result?
        } else if self.proposal.is_some() {
            None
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

fn focus_studio(ui: &Ui) {
    ui.ctx().send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
    ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
}

pub(crate) fn window_buttons(ui: &mut Ui, id: egui::ViewportId, detached: &mut bool) {
    if ui.ctx().embed_viewports() {
        *detached = false;
        return;
    }
    ui.horizontal_wrapped(|ui| {
        if ui.button(if *detached { "Dock preview" } else { "Separate preview window" }).clicked() {
            *detached = !*detached;
        }
        if *detached && ui.button("Show window").clicked() {
            ui.ctx().send_viewport_cmd_to(id, egui::ViewportCommand::Minimized(false));
            ui.ctx().send_viewport_cmd_to(id, egui::ViewportCommand::Focus);
        }
    });
}

pub(crate) fn window(ui: &Ui, id: egui::ViewportId, title: &str, detached: &mut bool, mut contents: impl FnMut(&mut Ui)) {
    ui.ctx().show_viewport_immediate(
        id,
        egui::ViewportBuilder::default().with_title(title).with_inner_size([460., 680.]).with_min_inner_size([300., 220.]),
        |ui, _| {
            egui::CentralPanel::default().show(ui, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(10., 8.);
                ui.spacing_mut().interact_size.y = 24.;
                if ui.input(|i| i.viewport().close_requested()) || ui.button("Dock preview").clicked() {
                    *detached = false;
                    focus_studio(ui);
                    return;
                }
                egui::ScrollArea::vertical().show(ui, |ui| contents(ui));
            });
        },
    );
}

fn preview_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("studio-panel-preview")
}

fn visibility_hint(controls: &[Control], index: usize) -> Option<String> {
    let hidden = controls.get(index)?;
    let mut cursor = index;
    let mut hint = None;
    while let Some(rule) = &controls.get(cursor)?.style.when {
        let Some(driver) = controls[..cursor].iter().position(|c| c.label == rule.control) else {
            return Some(format!("{} is hidden. Choose an earlier control under Show this control.", hidden.label));
        };
        let c = &controls[driver];
        if c.default != f32::from(rule.equals) {
            let choice = match &c.kind {
                ControlKind::Toggle => Some(if rule.equals == 0 { "Off" } else { "On" }),
                ControlKind::Choice(labels) => labels.get(usize::from(rule.equals)).map(String::as_str),
                _ => None,
            };
            let value = choice.map_or_else(|| rule.equals.to_string(), str::to_owned);
            hint = Some(format!("{} is hidden. Set {} to {value} first.", hidden.label, c.label));
        }
        cursor = driver;
    }
    hint
}

fn fields(ui: &mut Ui, controls: &mut [Control], index: usize, visual: bool) {
    let Some(c) = controls.get(index).cloned() else { return };
    let mut style = c.style.clone();
    ui.horizontal_wrapped(|ui| {
        ui.heading(c.label.as_str());
        ui.label(format!("{} – {}   ·   Default {}", c.min, c.max, c.default));
        if let Some(hint) = visibility_hint(controls, index) {
            ui.label(hint);
        }
        if ui.button("Clear fields").clicked() {
            style = ControlStyle::default();
        }
    });
    if visual {
        design(ui, controls, index, &c, &mut style);
    }
    ui.separator();
    text_field(ui, "Heading", "Optional section name", &mut style.section, 32);
    text_field(ui, "Guidance", "Help for artists", &mut style.hint, 120);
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

fn text_field(ui: &mut Ui, label: &str, hint: &str, value: &mut String, limit: usize) {
    ui.horizontal_wrapped(|ui| {
        let id = ui.label(label).id;
        let width = ui.available_width().clamp(120., 320.);
        ui.add(egui::TextEdit::singleline(value).desired_width(width).hint_text(hint).char_limit(limit)).labelled_by(id);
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
    text_field(ui, "Unit", "Optional display unit", &mut style.unit, 10);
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
    fn hidden_controls_explain_the_first_reachable_switch() {
        let draft = Draft::read(include_bytes!("../../examples/recipes/Chromapath.json")).unwrap();
        let mut controls = Artifact::prepare(&draft).unwrap().controls;
        for i in 0..2 {
            controls[i].kind = ControlKind::Toggle;
            controls[i].default = 0.;
            let driver = controls[i].label.clone();
            controls[i + 1].style.when = Some(craft_plugin_review::Condition { control: driver, equals: 1 });
        }
        controls[0].style.when = None;
        assert!(visibility_hint(&controls, 2).unwrap().contains(&controls[0].label));
        controls[0].default = 1.;
        assert!(visibility_hint(&controls, 2).unwrap().contains(&controls[1].label));
        controls[1].default = 1.;
        assert!(Control::visible(&controls, 2, &[]));
        assert!(visibility_hint(&controls, 2).is_none());
    }

    #[test]
    fn embedded_windows_redock_without_losing_the_panel_session() {
        let draft = Draft::read(include_bytes!("../../examples/recipes/Chromapath.json")).unwrap();
        let mut panel = Editor::resume(&draft, &Artifact::prepare(&draft).unwrap(), (false, true, 1)).unwrap();
        panel.controls[0].style.hint = "Try this".into();
        let before = panel.controls.clone();
        let ctx = egui::Context::default();
        ctx.set_embed_viewports(true);
        let mut output = ctx.run_ui(Default::default(), |ui| {
            assert!(matches!(panel.toolbar(ui, &draft), Ok(Action::Stay)));
        });
        output.textures_delta.clear();
        assert_eq!(panel.position(), (false, false, 1));
        assert_eq!(panel.controls, before);
    }

    #[test]
    fn inspector_shortcuts_wrap_and_focus_the_binding_without_changing_values() {
        let draft = Draft::read(include_bytes!("../../examples/recipes/Chromapath.json")).unwrap();
        let mut editor = Editor::new(&draft, &Artifact::prepare(&draft).unwrap());
        let before = editor.controls.clone();
        let ctx = egui::Context::default();
        let mut focus = None;
        for (key, expected) in [(egui::Key::OpenBracket, before.len() - 1), (egui::Key::CloseBracket, 0)] {
            let event = egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND };
            let mut output = ctx.run_ui(egui::RawInput { events: vec![event], ..Default::default() }, |ui| {
                editor.inspector(ui, true);
            });
            output.textures_delta.clear();
            let current = ctx.memory(|m| m.focused());
            assert!(current.is_some());
            assert_ne!(current, focus);
            focus = current;
            assert_eq!(editor.selected, expected);
            assert_eq!(editor.controls, before);
        }
    }

    #[test]
    fn shortcuts_preserve_draft_selection_and_trial_values() {
        let draft = Draft::read(include_bytes!("../../examples/recipes/Chromapath.json")).unwrap();
        let mut editor = Editor::new(&draft, &Artifact::prepare(&draft).unwrap());
        editor.selected = 3;
        editor.controls[3].style.group = "Curve controls".into();
        editor.controls[0].default = 0.42;
        let before = editor.controls.clone();
        let ctx = egui::Context::default();
        for (key, designing) in [(egui::Key::Num2, false), (egui::Key::Num1, true)] {
            let event = egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND };
            let mut output = ctx.run_ui(egui::RawInput { events: vec![event], ..Default::default() }, |ui| {
                assert!(matches!(editor.toolbar(ui, &draft), Ok(Action::Stay)));
            });
            output.textures_delta.clear();
            assert_eq!(editor.position(), (designing, false, 3));
            assert_eq!(editor.controls, before);
            assert_eq!(editor.changed_styles(), 1);
        }
    }

    #[test]
    fn style_undo_keeps_trial_values_and_new_edits_clear_redo() {
        let draft = Draft::read(include_bytes!("../../examples/recipes/Chromapath.json")).unwrap();
        let mut editor = Editor::new(&draft, &Artifact::prepare(&draft).unwrap());
        let before = editor.styles();
        editor.controls[0].style.group = "Highlights".into();
        editor.controls[1].style.compact = false;
        editor.record(before.clone());
        let after = editor.styles();
        editor.controls[0].default = 0.42;
        editor.restore(false);
        assert_eq!(editor.styles(), before);
        assert_eq!(editor.controls[0].default, 0.42);
        editor.restore(true);
        assert_eq!(editor.styles(), after);
        editor.restore(false);
        editor.controls[0].style.group = "Shadows".into();
        editor.record(before);
        editor.restore(true);
        assert_eq!(editor.controls[0].style.group, "Shadows");
    }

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
    fn justified_columns_keep_the_dial_inside_its_row() {
        let mut review = Review::default();
        review.import(include_bytes!("../../examples/recipes/Indigo.craftplugin")).unwrap();
        let offer = review.offer_for(Adapter::EffectLayerV16).unwrap();
        let mut values = offer.defaults();
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            ui.set_width(1000.);
            ui.columns(2, |cols| {
                craft_plugin_review::control_canvas!(&mut cols[0], ControlView::Dial, &offer.controls, &mut values, 0, None);
            });
        });
        let circles = output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Circle(c) => Some(c.radius),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert!(circles.iter().any(|r| *r > 20.));
        assert!(circles.iter().all(|r| *r <= 38.));
        output.textures_delta.clear();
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

    #[test]
    fn path_drag_moves_just_the_chosen_endpoint_while_enabled() {
        use craft_plugin_review::{Adapter, Control, Review};
        use egui::{Event, PointerButton, RawInput, pos2, vec2};
        let mut review = Review::default();
        review.import(include_bytes!("../../examples/recipes/SplitWash.craftplugin")).unwrap();
        let offer = review.offer_for(Adapter::PhotoSelectionV16).unwrap();
        let points = Control::points(&offer.controls);
        let rows = [0, 1, 2, 3];
        let before = offer.defaults();
        for disabled in [true, false] {
            let mut values = before.clone();
            let ctx = egui::Context::default();
            let click = |pressed, pos| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
            let mut origin = pos2(0., 0.);
            let mut changed = false;
            for frame in 0..4 {
                let start = origin + vec2(13. + 334. * before[2], 13. + 166. * before[3]);
                let stop = start - vec2(54., 38.);
                let events = match frame {
                    0 => vec![],
                    1 => vec![Event::PointerMoved(start), click(true, start)],
                    2 => vec![Event::PointerMoved(stop)],
                    _ => vec![click(false, stop)],
                };
                let mut output = ctx.run_ui(RawInput { events, ..Default::default() }, |ui| {
                    origin = ui.cursor().min;
                    if disabled {
                        ui.disable();
                    }
                    changed |= craft_plugin_review::control_canvas!(@path ui, &offer.controls, &mut values, &points, &rows);
                });
                output.textures_delta.clear();
            }
            assert_eq!(changed, !disabled);
            for i in 0..values.len() {
                if !disabled && [2, 3].contains(&i) {
                    assert!(values[i] < before[i]);
                } else {
                    assert_eq!(values[i], before[i]);
                }
            }
        }
    }
}
