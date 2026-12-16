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
                let style = &c.style;
                let include = if query.is_empty() {
                    style.tab == self.page
                } else {
                    [&c.label, &style.tab, &style.group, &style.section, &style.hint].iter().any(|v| v.to_lowercase().contains(&query))
                };
                (include && Control::visible(controls, i, values)).then_some(i)
            })
            .collect()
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
            let pages = nav.pages(controls, values);
            let mut changed = false;
            if controls.len() > 6 || controls.iter().any(|c| c.style.uses_workspace()) {
                ui.horizontal_wrapped(|ui| {
                    let label = ui.label("Find");
                    ui.add(egui::TextEdit::singleline(&mut nav.query).char_limit(64).desired_width(116.).hint_text("Search controls"))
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
            if rows.is_empty() && !nav.query.is_empty() {
                ui.weak("No matching controls.");
            }
            let filtering = !nav.query.is_empty();
            ui.data_mut(|data| data.insert_temp(id, nav));
            let points = Control::points(controls);
            let mut start = 0;
            while start < rows.len() {
                let first = rows[start];
                let style = &controls[first].style;
                let end = start
                    + rows[start..]
                        .iter()
                        .take_while(|&&i| {
                            let s = &controls[i].style;
                            s.group == style.group && s.tab == style.tab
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
                        ui.push_id(("control", i), |ui| {
                            if c.style.view == ControlView::Dial && ui.available_width() >= 320.0 {
                                ui.horizontal(|ui| {
                                    changed |= $crate::control_canvas!(ui, c.style.view, controls, values, i, None);
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().slider_width = (ui.available_width() * 0.42).clamp(72., 160.);
                                        changed |= $crate::control_widget!(ui, c, &mut values[i]);
                                    });
                                });
                                return;
                            }
                            if matches!(c.style.view, ControlView::Dial | ControlView::Meter | ControlView::Pad | ControlView::Curve) {
                                let partner = points.iter().find(|p| p.x == i).map(|p| p.y);
                                changed |= $crate::control_canvas!(ui, c.style.view, controls, values, i, partner);
                            }
                            changed |= $crate::control_widget!(ui, c, &mut values[i]);
                        });
                    };
                    let mut i = start;
                    while i < end {
                        let a = rows[i];
                        if i + 1 < end && controls[a].style.compact && controls[rows[i + 1]].style.compact && ui.available_width() >= 396.0 {
                            ui.columns(2, |cols| {
                                for (col, idx) in cols.iter_mut().zip([a, rows[i + 1]]) {
                                    col.spacing_mut().slider_width = (col.available_width() * 0.4).clamp(60., 140.);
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
                        .id_salt(("group", style.tab.as_str(), style.group.as_str(), first))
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
        ui.push_id(id, |ui| render_panel(ui, controls, values)).inner
    }};
}
