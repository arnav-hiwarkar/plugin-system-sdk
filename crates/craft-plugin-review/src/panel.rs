//! Layout for reviewed parameters. Host-owned navigation never contains document data or grants.

use crate::{Control, ControlView};

pub(crate) fn validate(controls: &[Control]) -> Result<(), String> {
    let points = Control::points(controls);
    for (i, c) in controls.iter().enumerate() {
        match c.style.view {
            ControlView::Pad if !points.iter().any(|p| p.x == i) => {
                return Err(format!("{} needs paired Name X and Name Y sliders with range 0–1.", c.label));
            }
            ControlView::Curve
                if !controls
                    .get(i..i + 4)
                    .is_some_and(|slice| slice.iter().all(|axis| axis.kind.is_continuous() && axis.min == 0.0 && axis.max == 1.0)) =>
            {
                return Err(format!("{} needs four consecutive unit sliders for two curve handles.", c.label));
            }
            _ => {}
        }
    }
    Ok(())
}

#[derive(Clone, Default)]
pub struct Navigation {
    pub page: String,
    pub query: String,
}

impl Navigation {
    pub fn pages<'a>(&mut self, controls: &'a [Control], values: &[f32]) -> Vec<&'a str> {
        let mut pages = Vec::new();
        for (index, c) in controls.iter().enumerate() {
            let tab = c.style.tab.as_str();
            if Control::visible(controls, index, values) && !pages.contains(&tab) {
                pages.push(tab);
            }
        }
        if !pages.contains(&self.page.as_str()) {
            self.page = pages.first().copied().unwrap_or_default().into();
        }
        pages
    }

    pub fn rows(&self, controls: &[Control], values: &[f32]) -> Vec<usize> {
        let query = self.query.trim().to_lowercase();
        controls
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                let include = if query.is_empty() { c.style.tab == self.page } else { Self::matches(controls, i, &query) };
                (include && Control::visible(controls, i, values)).then_some(i)
            })
            .collect()
    }

    // Use declaration boundaries even when a condition hides the first row.
    pub fn group_start(controls: &[Control], i: usize) -> usize {
        let Some(style) = controls.get(i).map(|c| &c.style) else { return i };
        controls[..i].iter().rposition(|c| c.style.tab != style.tab || c.style.group != style.group).map_or(0, |n| n + 1)
    }

    pub fn section(controls: &[Control], i: usize) -> &str {
        let Some(group) = controls.get(Self::group_start(controls, i)..=i) else { return "" };
        group.iter().rev().map(|c| c.style.section.as_str()).find(|s| !s.is_empty()).unwrap_or_default()
    }

    fn matches(controls: &[Control], i: usize, query: &str) -> bool {
        let c = &controls[i];
        [c.label.as_str(), &c.style.tab, &c.style.group, Self::section(controls, i), &c.style.hint].iter().any(|v| v.to_lowercase().contains(query))
    }

    pub fn hidden_matches(&self, controls: &[Control], values: &[f32]) -> Vec<String> {
        let query = self.query.trim().to_lowercase();
        let mut hints = Vec::new();
        if query.is_empty() {
            return hints;
        }
        for (i, c) in controls.iter().enumerate() {
            if !Self::matches(controls, i, &query) || Control::visible(controls, i, values) {
                continue;
            }
            let mut cursor = i;
            let mut reason = None;
            while let Some(rule) = &controls[cursor].style.when {
                let Some(driver) = controls[..cursor].iter().position(|d| d.label == rule.control) else {
                    reason = Some("The controlling parameter is missing. Reload the package.".to_owned());
                    break;
                };
                let d = &controls[driver];
                if values.get(driver).copied().unwrap_or(d.default) != f32::from(rule.equals) {
                    let target = match &d.kind {
                        crate::ControlKind::Toggle => Some(if rule.equals == 0 { "Off" } else { "On" }),
                        crate::ControlKind::Choice(names) => names.get(usize::from(rule.equals)).map(String::as_str),
                        _ => None,
                    }
                    .map_or_else(|| rule.equals.to_string(), str::to_owned);
                    reason = Some(format!("Set {} to {target} first.", d.label));
                }
                cursor = driver;
            }
            if let Some(reason) = reason {
                hints.push(format!("{} is hidden. {reason}", c.label));
            }
        }
        hints
    }
}

/// Draw an editable panel in the calling editor. Changes are proposals, never permission or project edits.
#[macro_export]
macro_rules! control_panel {
    ($ui:expr, $id:expr, $controls:expr, $values:expr $(,)?) => {{
        fn render_panel(ui: &mut egui::Ui, controls: &[$crate::Control], values: &mut [f32]) -> bool {
            use $crate::{Control, ControlView, panel::Navigation};
            let Some(values) = values.get_mut(..controls.len()) else {
                ui.label("Reload the package to restore its control bindings.");
                return false;
            };
            if controls.is_empty() {
                return false;
            }
            let id = ui.make_persistent_id("control navigation");
            let mut nav = ui.data_mut(|data| data.get_temp::<Navigation>(id)).unwrap_or_default();
            nav.pages(controls, values);
            let mut changed = false;
            if controls.len() > 6 || controls.iter().any(|c| c.style.uses_workspace() || c.style.when.is_some()) {
                let field_width = (ui.available_width() - 48.).clamp(48., 180.);
                ui.horizontal_wrapped(|ui| {
                    let label = ui.label("Find");
                    ui.add(egui::TextEdit::singleline(&mut nav.query).char_limit(64).desired_width(field_width).hint_text("Search controls"))
                        .labelled_by(label.id);
                    if !nav.query.is_empty() && ui.button("Clear").clicked() {
                        nav.query.clear();
                    }
                    if ui.button("Reset visible").on_hover_text("Restore the listed parameters to package defaults").clicked() {
                        for index in nav.rows(controls, values) {
                            let v = controls[index].default;
                            changed |= values[index] != v;
                            values[index] = v;
                        }
                    }
                });
            } else {
                nav.query.clear();
            }
            let pages = nav.pages(controls, values);
            if pages.len() > 1 && nav.query.trim().is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for tab in pages {
                        let title = if tab.is_empty() { "General" } else { tab };
                        if ui.selectable_label(nav.page == tab, title).clicked() {
                            nav.page = tab.into();
                        }
                    }
                });
            }
            let rows = nav.rows(controls, values);
            let filtering = !nav.query.trim().is_empty();
            let hidden = nav.hidden_matches(controls, values);
            if rows.is_empty() && filtering && hidden.is_empty() {
                ui.weak("No matching controls.");
            }
            for hint in hidden { ui.label(hint); }
            let root = ui.make_persistent_id("bindings");
            ui.data_mut(|data| data.insert_temp(id, nav));
            let points = Control::points(controls);
            let mut start = 0;
            while start < rows.len() {
                let first = rows[start];
                let style = &controls[first].style;
                let group = Navigation::group_start(controls, first);
                let end = start
                    + rows[start..]
                        .iter()
                        .take_while(|&&i| {
                            Navigation::group_start(controls, i) == group
                        })
                        .count();
                let mut body = |ui: &mut egui::Ui| {
                    if !filtering && !style.group.is_empty() {
                        changed |= $crate::control_canvas!(@path ui, controls, values, &points, &rows[start..end]);
                    }
                    let mut draw = |ui: &mut egui::Ui, i: usize| {
                        if !Control::visible(controls, i, values) {
                            return;
                        }
                        let c = &controls[i];
                        let binding = root.with((i, &c.label));
                        ui.scope_builder(egui::UiBuilder::new().scope_id(binding), |ui| {
                            let field = |ui: &mut egui::Ui, values: &mut [f32]| {
                                ui.scope_builder(egui::UiBuilder::new().scope_id(binding.with("field")), |ui| {
                                    let mut edited = $crate::control_widget!(@field ui, c, &mut values[i]);
                                    let reset = ui.scope_builder(egui::UiBuilder::new().scope_id(binding.with("reset")), |ui| {
                                        ui.add_enabled(values[i] != c.default, egui::Button::new(format!("Reset {}", c.label)).small().wrap())
                                            .on_hover_text(format!("Restore {}{}", c.default, c.style.unit)).clicked()
                                    });
                                    if reset.inner {
                                        values[i] = c.default;
                                        edited = true;
                                    }
                                    if !c.style.hint.is_empty() { ui.weak(c.style.hint.as_str()); }
                                    edited
                                }).inner
                            };
                            if c.style.view == ControlView::Dial && ui.available_width() >= 320.0 {
                                ui.horizontal(|ui| {
                                    ui.scope_builder(egui::UiBuilder::new().scope_id(binding.with("graphic"))
                                        .layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
                                            ui.set_width(80.);
                                            changed |= $crate::control_canvas!(ui, c.style.view, controls, values, i, None);
                                        });
                                    ui.vertical(|ui| changed |= field(ui, values));
                                });
                                return;
                            }
                            if matches!(c.style.view, ControlView::Dial | ControlView::Meter | ControlView::Pad | ControlView::Curve) {
                                let partner = points.iter().find(|p| p.x == i).map(|p| p.y);
                                let listed = match c.style.view {
                                    ControlView::Pad => partner.is_some_and(|y| rows.contains(&y)),
                                    ControlView::Curve => (i..i+4).all(|axis| rows.contains(&axis)),
                                    _ => true,
                                };
                                if listed {
                                    ui.scope_builder(egui::UiBuilder::new().scope_id(binding.with("graphic")), |ui| {
                                        changed |= $crate::control_canvas!(ui, c.style.view, controls, values, i, partner);
                                    });
                                } else {
                                    ui.weak("Show all linked coordinates together to edit the shape. You can still enter this value.");
                                }
                            }
                            changed |= field(ui, values);
                        });
                    };
                    if filtering {
                        ui.strong(match (style.tab.as_str(), style.group.as_str()) {
                            ("", "") => "General".to_owned(),
                            ("", name) | (name, "") => name.to_owned(),
                            (tab, group) => format!("{tab} / {group}"),
                        });
                    }
                    let mut i = start;
                    let mut previous = "";
                    while i < end {
                        let a = rows[i];
                        let section = Navigation::section(controls, a);
                        if section != previous && !section.is_empty() {
                            ui.separator();
                            ui.strong(section);
                        }
                        previous = section;
                        if i + 1 < end && controls[a].style.compact && controls[rows[i + 1]].style.compact
                            && Navigation::section(controls, rows[i+1]) == section && ui.available_width() >= 396.0 {
                            ui.columns(2, |cols| {
                                for (col, idx) in cols.iter_mut().zip([a, rows[i + 1]]) {
                                    draw(col, idx);
                                }
                            });
                            i += 2;
                        } else {
                            draw(ui, a);
                            i += 1;
                        }
                    }
                };
                if style.group.is_empty() || filtering {
                    body(ui);
                } else {
                    egui::CollapsingHeader::new(style.group.as_str())
                        .id_salt(("group", style.tab.as_str(), style.group.as_str(), group))
                        .default_open(true)
                        .show(ui, body);
                }
                start = end;
            }
            changed
        }
        let ui = &mut *$ui;
        let id = $id;
        let controls: &[$crate::Control] = $controls;
        let values: &mut [f32] = $values;
        let scope = ui.make_persistent_id(id);
        ui.scope_builder(egui::UiBuilder::new().scope_id(scope), |ui| render_panel(ui, controls, values)).inner
    }};
}
