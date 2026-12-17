//! Folder browser. Only the host can choose a directory or begin a fresh review.
use super::{Entry, Host, Library, Route};
use std::{collections::BTreeSet, sync::Arc};

#[derive(Debug)]
pub(super) struct Listing {
    query: String,
    favorites: BTreeSet<String>,
    only_favorites: bool,
    indices: Arc<[usize]>,
}

#[derive(Debug)]
pub enum Action {
    ChooseFolder,
    Review(Box<Entry>),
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
        crate::health::check(&self.descriptor.status.digest)?;
        let target = self.target(host)?;
        if let Some(reason) = &target.refusal {
            return Err(reason.clone());
        }
        if target.route == Route::Receipt {
            return Err("Inspection only. Open this receipt in Studio.".into());
        }
        if !routes.is_empty() && !routes.iter().any(|route| route.accepts(target.route)) {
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

    /// Keep only the last display order. File identity, conflicts, target
    /// support and preview health are still checked independently.
    pub fn display_rows(&mut self) -> Arc<[usize]> {
        if let Some(rows) = &self.rows
            && rows.query == self.query
            && rows.only_favorites == self.only_favorites
            && rows.favorites == self.favorites
        {
            return rows.indices.clone();
        }
        let indices: Arc<[usize]> = self.panel_rows().into();
        self.rows = (self.query.len() <= 1024 && self.favorites.len() <= 1024).then(|| Listing {
            query: self.query.clone(),
            favorites: self.favorites.clone(),
            only_favorites: self.only_favorites,
            indices: indices.clone(),
        });
        indices
    }

    pub(super) fn sorted_matches(&self, entries: &[Entry]) -> Vec<usize> {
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
    ($ui:expr, $library:expr, $host:expr, $routes:expr $(,)?) => {
        $crate::library_panel!($ui, $library, $host, $routes, |_| {})
    };
    ($ui:expr, $library:expr, $host:expr, $routes:expr, $register_folder:expr $(,)?) => {{
        fn show_defaults(ui: &mut egui::Ui, illustration: &$crate::library::Illustration) {
            use $crate::library::Illustration;
            match illustration {
                Illustration::Card { headline, badge } => {
                    ui.small("Card defaults · sample layout");
                    ui.group(|ui| {
                        ui.add(egui::Label::new(egui::RichText::new(headline.as_str()).strong()).truncate()).on_hover_text(headline.as_str());
                        if let Some(label) = badge {
                            ui.horizontal_wrapped(|ui| {
                                ui.strong("◆");
                                ui.label(format!("{label} · shown"));
                            });
                        } else {
                            ui.small("Badge hidden");
                        }
                    });
                }
                Illustration::Defaults { colors, levels } => {
                    ui.small("Declared defaults · sample");
                    if !colors.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            for &[r, g, b] in colors {
                                let (rect, _) = ui.allocate_exact_size(egui::vec2(20., 16.), egui::Sense::hover());
                                ui.painter().rect_filled(rect, 2., egui::Color32::from_rgb(r, g, b));
                                ui.small(format!("#{r:02X}{g:02X}{b:02X}"));
                            }
                        });
                    }
                    for (label, level) in levels {
                        ui.horizontal_wrapped(|ui| {
                            let (rect, _) = ui.allocate_exact_size(egui::vec2(80., 8.), egui::Sense::hover());
                            ui.painter().rect_filled(rect, 2., ui.visuals().extreme_bg_color);
                            let fill = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width() * *level, rect.height()));
                            ui.painter().rect_filled(fill, 2., ui.visuals().selection.bg_fill);
                            ui.small(format!("{label} · {:.0}% of range", *level * 100.));
                        });
                    }
                }
                Illustration::Wipe { slant, reverse, softness } => {
                    let direction = if *reverse { "←" } else { "→" };
                    ui.small(format!("Wipe edge {direction} · slant {slant:.2} · softness {softness:.3}"));
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(96., 48.), egui::Sense::hover());
                    ui.painter().rect_filled(rect, 2., ui.visuals().extreme_bg_color);
                    let offset = rect.width() * 0.5 * *slant;
                    let x = if *reverse { -offset } else { offset };
                    ui.painter().line_segment(
                        [rect.center_top() - egui::vec2(x, 0.), rect.center_bottom() + egui::vec2(x, 0.)],
                        egui::Stroke::new(2., ui.visuals().text_color()),
                    );
                }
                Illustration::None => {
                    ui.small("No visual defaults available.");
                }
            }
        }
        fn saved_actions(
            ui: &mut egui::Ui,
            library: &mut $crate::library::Library,
            host: $crate::library::Host,
            routes: &[$crate::library::Route],
            mut register_folder: impl FnMut(egui::Rect),
        ) -> Option<$crate::library::Action> {
            use $crate::library::{Action, Host};
            let label = ui.label("Find a saved action");
            let search = ui.make_persistent_id("alias-search");
            let enter = ui.is_enabled()
                && ui.ctx().memory(|m| m.has_focus(search))
                && ui.ctx().input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
            ui.add(egui::TextEdit::singleline(&mut library.alias_query).id(search).char_limit(48).hint_text("Enter opens an exact or unique match"))
                .labelled_by(label.id);
            let keyboard = if enter { library.keyboard_alias() } else { None };
            let found = library.matching_aliases();
            if found.is_empty() {
                ui.small("No matching actions. Clear the action search to see all.");
            }
            let mut remove = None;
            let mut action = None;
            for alias in &found {
                let selected = keyboard.is_some_and(|a| a.name == alias.name);
                let result = library.resolve_alias(&alias.name, host, routes);
                ui.push_id(&alias.name, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let verb = if host == Host::Studio { "Inspect" } else { "Review" };
                        let open = ui.add_enabled(result.is_ok(), egui::Button::new(format!("{verb} · {}", alias.name))).clicked();
                        if open || selected {
                            action = result.as_ref().ok().map(|entry| Action::Review(Box::new((*entry).clone())));
                        }
                        if ui.button(format!("Remove {}", alias.name)).clicked() {
                            remove = Some(alias.name.clone());
                        }
                    });
                    let [major, minor, patch] = alias.version;
                    ui.add(
                        egui::Label::new(format!(
                            "{} · {major}.{minor}.{patch} · {}",
                            alias.id,
                            alias.path.file_name().unwrap_or_default().to_string_lossy()
                        ))
                        .truncate(),
                    )
                    .on_hover_text(format!("{}\n{}", alias.path.display(), alias.digest));
                    if let Err(reason) = result {
                        ui.colored_label(ui.visuals().error_fg_color, reason);
                    }
                });
            }
            if let Some(name) = remove {
                library.remove_alias(&name);
                library.alias_message = None;
                library.alias_query.clear();
                ui.ctx().request_repaint();
                return None;
            }
            action
        }
        fn browse(
            ui: &mut egui::Ui,
            library: &mut $crate::library::Library,
            host: $crate::library::Host,
            routes: &[$crate::library::Route],
            mut register_folder: impl FnMut(egui::Rect),
        ) -> Option<$crate::library::Action> {
            use $crate::library::{Action, Host};
            const PAGE: usize = 4;
            if host != Host::Studio && $crate::Review::safe_start() {
                ui.label("Inspection only · Package access is off. Restart without CRAFT_PLUGIN_SAFE_MODE=1 to enable packages.");
            }
            if library.poll() {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(80));
            }
            let choose = ui
                .horizontal_wrapped(|ui| {
                    ui.strong("Local library");
                    let folder = ui.button("Choose folder…");
                    register_folder(folder.rect);
                    let choose = folder.clicked();
                    if library.folder().is_some() {
                        if ui.add_enabled(!library.busy(), egui::Button::new("Refresh")).clicked() {
                            if let Err(reason) = library.refresh() {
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
                ui.horizontal_wrapped(|ui| {
                    ui.spinner();
                    ui.label(format!("Checking packages… {} files inspected", library.checked_files()));
                    if ui.button("Cancel scan").clicked() {
                        library.cancel_scan();
                        ui.ctx().request_repaint();
                    }
                });
                return None;
            }
            if let Some(reason) = library.error() {
                ui.colored_label(ui.visuals().error_fg_color, reason);
                return None;
            }
            if let Some(change) = library.refresh_report() {
                ui.label(change.summary.as_str());
                if !change.details.is_empty() {
                    ui.collapsing("Changes since last scan", |ui| {
                        for line in &change.details {
                            ui.label(line.as_str());
                        }
                    });
                }
                if ui.small_button("Dismiss refresh report").clicked() {
                    library.dismiss_refresh();
                }
            }
            if library.has_aliases() {
                let action = ui.collapsing("Saved actions · this session", |ui| saved_actions(ui, library, host, routes)).body_returned.flatten();
                if action.is_some() {
                    return action;
                }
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
            ui.add(
                egui::TextEdit::singleline(&mut library.query)
                    .id(search)
                    .char_limit(256)
                    .hint_text("Search name, operation, file or ID")
                    .desired_width(width),
            );
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut library.only_favorites, "Favorites only");
                if ui.small_button("Clear filters").clicked() {
                    library.only_favorites = false;
                    library.query.clear();
                }
            });
            let rows = library.display_rows();
            let waiting = library.needs_selection();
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
                if waiting && step == 0 {
                    ui.small("Select an entry or use ↑ ↓ in search to choose one.");
                } else {
                    if waiting && step == 1 {
                        pos = 0;
                    } else {
                        pos = pos.saturating_add_signed(step).min(rows.len() - 1);
                    }
                    ui.small(format!("{} of {}  ·  In search ↑ ↓ select, Enter opens", pos + 1, rows.len()));
                }
            });
            let mut choice = (!waiting || step != 0).then_some(rows[pos]);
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
                                choice = Some(i);
                            }
                        }
                        let row =
                            ui.add(egui::Button::selectable(Some(i) == choice, name).truncate()).on_hover_text(entry.path.display().to_string());
                        if row.clicked() {
                            choice = Some(i);
                            row.request_focus();
                            ui.ctx().request_repaint();
                        }
                    });
                });
            }
            let index = choice?;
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
            if let Some(preview) = library.illustration(index) {
                show_defaults(ui, preview);
            }
            ui.collapsing("Requirements", |ui| {
                ui.label(d.contract.summary());
            });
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
            if let Some(activity) = $crate::health::activity(&d.status.digest) {
                ui.small(format!(
                    "This session · {} pending · {} completed · {} cancelled · {} refused · {} timeouts · {} failed",
                    activity.pending, activity.completed, activity.cancelled, activity.refused, activity.timed_out, activity.failed
                ));
                if activity.pending != 0 {
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(150));
                }
                if activity.paused() && host != Host::Studio && !$crate::Review::safe_start() {
                    ui.label("Resetting the pause clears this build’s activity. Access remains off.");
                    if ui.add_enabled(activity.pending == 0, egui::Button::new("Allow another preview attempt")).clicked() {
                        $crate::health::allow_retry(&d.status.digest);
                        ui.ctx().request_repaint();
                    }
                }
            }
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
            let action = (eligible.is_ok() && (quick_open || open || (enter && !waiting))).then(|| Action::Review(Box::new(entry.clone())));
            let digest = toggle.then(|| d.status.digest.clone());
            let name_id = ui.make_persistent_id(("action-name", &entry.path, &d.status.digest));
            if library.cursor != Some(index) {
                library.alias_name.clear();
                library.alias_message = None;
            }
            library.select_row(index);
            if eligible.is_ok() {
                let label = ui.label("Name an action for this package");
                if ui.add(egui::TextEdit::singleline(&mut library.alias_name).id(name_id).char_limit(48)).labelled_by(label.id).changed() {
                    library.alias_message = None;
                }
                if ui.button("Save action for this session").clicked() {
                    let name = library.alias_name.trim().to_owned();
                    library.alias_message = Some(match library.save_alias(&name, host, routes) {
                        Ok(()) => {
                            library.alias_name.clear();
                            library.alias_query.clear();
                            format!("Saved {name}. Open Saved actions above to find it.")
                        }
                        Err(reason) => reason,
                    });
                    ui.ctx().request_repaint();
                }
                if let Some(message) = &library.alias_message {
                    ui.label(message.as_str());
                }
            }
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
        ($ui).push_id(format!("library-{host:?}-{routes:?}"), |ui| browse(ui, library, host, routes, $register_folder)).inner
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
            suite: None,
            conflict: false,
            descriptor: Descriptor {
                contract: crate::contract::Contract::card(),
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
