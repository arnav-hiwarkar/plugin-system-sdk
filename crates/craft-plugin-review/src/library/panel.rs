//! Folder browser. Only the host can choose a directory or begin a fresh review.
use super::{Entry, Host, Library, Route};

#[derive(Debug)]
pub enum Action {
    ChooseFolder,
    Review(Entry),
}

impl Entry {
    /// Browsing never grants access. Even Studio must respect ambiguous identities.
    pub fn panel_eligibility(&self, host: Host, routes: &[Route]) -> Result<(), String> {
        if self.conflict {
            return Err("Conflict — different files claim this identity. Keep one version and refresh.".into());
        }
        if host == Host::Studio {
            return Ok(());
        }
        let target = self.target(host)?;
        if let Some(reason) = &target.refusal {
            return Err(reason.clone());
        }
        if target.route == Route::Receipt {
            return Err("Inspection only. Open this receipt in Studio.".into());
        }
        if !routes.is_empty() && !routes.contains(&target.route) {
            return Err(format!("Use {} for this package. It needs {}.", target.menu, target.selection));
        }
        Ok(())
    }
}

impl Library {
    /// Retain catalog indices through sorting and filtering, even for duplicate titles.
    pub fn panel_rows(&self) -> Vec<usize> {
        self.report().map_or_else(Vec::new, |report| self.sorted_matches(&report.entries))
    }

    fn sorted_matches(&self, entries: &[Entry]) -> Vec<usize> {
        let query = self.query.trim().to_lowercase();
        let mut rows = Vec::new();
        for (index, entry) in entries.iter().enumerate() {
            let d = &entry.descriptor;
            let favorite = self.favorites.contains(&d.status.digest);
            if self.only_favorites && !favorite {
                continue;
            }
            let title = d.title.to_lowercase();
            if !query.is_empty()
                && !title.contains(&query)
                && ![&d.operation, &d.status.id, &d.status.digest, &d.detail, &d.permission].iter().any(|s| s.to_lowercase().contains(&query))
                && !entry.path.file_name().is_some_and(|name| name.to_string_lossy().to_lowercase().contains(&query))
            {
                continue;
            }
            rows.push((!favorite, title, &d.status.id, std::cmp::Reverse(d.status.version), &entry.path, index));
        }
        rows.sort_unstable();
        rows.into_iter().map(|row| row.5).collect()
    }
}

/// Render inside the host's existing scroll region. Scope repeated instances with ui.push_id.
#[macro_export]
macro_rules! library_panel {
    ($ui:expr, $library:expr, $host:expr, $routes:expr $(,)?) => {{
        fn browse(
            ui: &mut egui::Ui,
            library: &mut $crate::library::Library,
            host: $crate::library::Host,
            routes: &[$crate::library::Route],
        ) -> Option<$crate::library::Action> {
            use $crate::library::{Action, Host};
            const PAGE: usize = 4;
            if library.poll() {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(80));
            }
            let folder = library.folder().map(std::path::Path::to_owned);
            let choose = ui
                .horizontal_wrapped(|ui| {
                    ui.strong("Local library");
                    let choose = ui.button("Choose folder…").clicked();
                    if let Some(path) = &folder {
                        if ui.add_enabled(!library.busy(), egui::Button::new("Refresh")).clicked() {
                            if let Err(reason) = library.start(path.clone()) {
                                ui.colored_label(ui.visuals().error_fg_color, reason);
                            }
                        }
                        if ui.button("Forget").clicked() {
                            library.clear();
                        }
                    }
                    choose
                })
                .inner;
            if choose {
                return Some(Action::ChooseFolder);
            }
            if let Some(path) = library.folder() {
                ui.add(egui::Label::new(path.display().to_string()).truncate()).on_hover_text(path.display().to_string());
            }
            if library.busy() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Checking packages…");
                });
                return None;
            }
            if let Some(reason) = library.error() {
                ui.colored_label(ui.visuals().error_fg_color, reason);
                return None;
            }
            let Some(report) = library.report() else {
                ui.weak("Browse local .craftplugin files. Packages stay Off until you approve them.");
                return None;
            };
            if !report.rejected.is_empty() {
                ui.collapsing(format!("{} files skipped — show reasons", report.rejected.len()), |ui| {
                    for (path, reason) in &report.rejected {
                        ui.label(format!("{} — {reason}", path.display()));
                    }
                });
            }
            if report.entries.is_empty() {
                ui.label("No readable packages in this folder.");
                return None;
            }

            let search = ui.make_persistent_id("search");
            let (mut step, enter) = if ui.is_enabled() && ui.ctx().memory(|m| m.has_focus(search)) {
                ui.ctx().input_mut(|i| {
                    let mut key = |key| i.consume_key(egui::Modifiers::NONE, key);
                    let step = if key(egui::Key::ArrowUp) {
                        -1
                    } else if key(egui::Key::ArrowDown) {
                        1
                    } else {
                        0
                    };
                    (step, key(egui::Key::Enter))
                })
            } else {
                (0, false)
            };
            let width = ui.available_width();
            ui.add(egui::TextEdit::singleline(&mut library.query).id(search).hint_text("Search name, operation, file or ID").desired_width(width));
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut library.only_favorites, "Favorites only");
                if ui.small_button("Clear filters").clicked() {
                    library.only_favorites = false;
                    library.query.clear();
                }
            });
            let rows = library.panel_rows();
            if rows.is_empty() {
                library.cursor = None;
                ui.label("No matches. Clear filters to see all packages.");
                return None;
            }
            let mut pos = rows.iter().position(|&i| Some(i) == library.cursor).unwrap_or(0);
            ui.horizontal_wrapped(|ui| {
                if rows.len() > PAGE {
                    if ui.add_enabled(pos >= PAGE, egui::Button::new("Previous")).clicked() {
                        step = -(PAGE as isize);
                    }
                    if ui.add_enabled(pos / PAGE < (rows.len() - 1) / PAGE, egui::Button::new("Next")).clicked() {
                        step = PAGE as isize;
                    }
                }
                pos = pos.saturating_add_signed(step).min(rows.len() - 1);
                ui.small(format!("{} of {}  ·  In search ↑ ↓ select, Enter opens", pos + 1, rows.len()));
            });
            let mut index = rows[pos];
            let mut quick_open = false;
            let report = library.report()?;
            for &i in rows.iter().skip(pos / PAGE * PAGE).take(PAGE) {
                let entry = report.entries.get(i)?;
                let d = &entry.descriptor;
                let mark = if library.favorites.contains(&d.status.digest) { "★ " } else { "" };
                let state = if entry.conflict {
                    "Conflict"
                } else if entry.panel_eligibility(host, routes).is_err() {
                    "Unavailable"
                } else {
                    "Off"
                };
                let name = format!("{mark}{}  ·  {state}  ·  {}", d.title, d.operation);
                ui.push_id((&entry.path, &d.status.digest), |ui| {
                    ui.horizontal(|ui| {
                        if entry.panel_eligibility(host, routes).is_ok() {
                            let label = if host == Host::Studio { "Inspect" } else { "Review" };
                            if ui.small_button(label).clicked() {
                                quick_open = true;
                                index = i;
                            }
                        }
                        let row = ui.add(egui::Button::selectable(i == index, name).truncate()).on_hover_text(entry.path.display().to_string());
                        if row.clicked() {
                            index = i;
                            row.request_focus();
                            ui.ctx().request_repaint();
                        }
                    });
                });
            }
            let entry = report.entries.get(index)?;
            let d = &entry.descriptor;
            let [major, minor, patch] = d.status.version;
            ui.separator();
            ui.strong(format!("{}  ·  {major}.{minor}.{patch}", d.title));
            ui.small(format!("{}  ·  {}", d.status.id, entry.path.file_name().unwrap_or_default().to_string_lossy())).on_hover_text(format!(
                "{}\n{}",
                entry.path.display(),
                d.status.digest
            ));
            ui.label(format!("{} — {}", d.operation, d.detail));
            ui.label(format!("Permission requested — {}", d.permission));
            for target in &d.targets {
                if host == Host::Studio || target.host == host {
                    ui.label(format!("{:?} · {} · {}", target.host, target.menu, target.selection));
                    if let Some(reason) = target.refusal.as_ref().filter(|_| host == Host::Studio) {
                        ui.weak(reason.as_str());
                    }
                }
            }
            let eligible = entry.panel_eligibility(host, routes);
            if let Err(reason) = &eligible {
                ui.colored_label(ui.visuals().error_fg_color, reason.as_str());
            }
            let mut favorite = library.favorites.contains(&d.status.digest);
            let label = if host == Host::Studio { "Inspect" } else { "Review · Off" };
            let (open, toggle) = ui
                .push_id((&entry.path, &d.status.digest, "actions"), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let open = ui.add_enabled(eligible.is_ok(), egui::Button::new(label)).clicked();
                        (open, ui.checkbox(&mut favorite, "Favorite").changed())
                    })
                    .inner
                })
                .inner;
            let action = (eligible.is_ok() && (quick_open || open || enter)).then(|| Action::Review(entry.clone()));
            let digest = toggle.then(|| d.status.digest.clone());
            library.cursor = Some(index);
            if let Some(digest) = digest {
                if favorite {
                    library.favorites.insert(digest);
                } else {
                    library.favorites.remove(&digest);
                }
                ui.ctx().request_repaint();
            }
            action
        }
        let host = $host;
        let routes: &[$crate::library::Route] = $routes;
        let library: &mut $crate::library::Library = $library;
        ($ui).push_id(format!("library-{host:?}-{routes:?}"), |ui| browse(ui, library, host, routes)).inner
    }};
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Status,
        library::{Descriptor, Target},
    };

    fn sample(title: &str, digest: &str) -> Entry {
        Entry {
            path: format!("{digest}.craftplugin").into(),
            conflict: false,
            descriptor: Descriptor {
                status: Status {
                    id: format!("sample.{digest}"),
                    version: [1, 0, 0],
                    digest: digest.into(),
                    schema: "sample",
                    finishes: vec![],
                    comparison: None,
                    enabled: false,
                },
                title: title.into(),
                operation: "Tint".into(),
                detail: "Warm".into(),
                permission: "Selected layer".into(),
                targets: vec![Target {
                    host: Host::EffectCraft,
                    route: Route::Layer,
                    menu: "Layers".into(),
                    selection: "One layer".into(),
                    refusal: None,
                }],
            },
        }
    }

    #[test]
    fn filters_keep_absolute_indices_and_favorites_follow_content() {
        let mut library = Library::default();
        let entries = [sample("Zinc", "z"), sample("Amber", "b"), sample("amber", "a")];
        assert_eq!(library.sorted_matches(&entries), [2, 1, 0]);
        library.favorites.insert("b".into());
        assert_eq!(library.sorted_matches(&entries), [1, 2, 0]);
        library.query = " AMBER ".into();
        assert_eq!(library.sorted_matches(&entries), [1, 2]);
        library.only_favorites = true;
        assert_eq!(library.sorted_matches(&entries), [1]);
        library.query = "sample.a".into();
        assert!(library.sorted_matches(&entries).is_empty());
    }

    #[test]
    fn routes_cannot_bypass_refusals_or_conflicts() {
        let mut entry = sample("Amber", "a");
        let host = Host::EffectCraft;
        assert!(entry.panel_eligibility(host, &[Route::Layer]).is_ok());
        assert!(entry.panel_eligibility(host, &[Route::Card]).is_err());
        assert!(entry.panel_eligibility(Host::PhotoCraft, &[]).is_err());
        entry.descriptor.targets[0].refusal = Some("Unsupported".into());
        assert!(entry.panel_eligibility(host, &[]).is_err());
        entry.descriptor.targets[0].refusal = None;
        entry.descriptor.targets[0].route = Route::Receipt;
        assert!(entry.panel_eligibility(host, &[]).is_err());
        assert!(entry.panel_eligibility(Host::Studio, &[]).is_ok());
        entry.conflict = true;
        assert!(entry.panel_eligibility(Host::Studio, &[]).is_err());
    }
}
