use craft_plugin_review::{
    library::Library,
    local_copy::{Action, Proposal, Summary},
};
use eframe::egui::{self, Ui};
use std::path::Path;

#[cfg(test)]
mod tests;

pub(super) enum Page {
    Pending(Box<Proposal>),
    Complete(Summary, Option<String>),
    Failed(String),
}

pub(super) fn choose(ui: &mut Ui, folder: Option<&Path>) -> Option<Page> {
    let Some(folder) = folder else {
        ui.label("Choose a library folder below to manage local copies.");
        return None;
    };
    let action = ui
        .horizontal_wrapped(|ui| {
            ui.strong("Local copies");
            for (action, label) in [(Action::Stage, "Stage a copy…"), (Action::Retire, "Retire a copy…"), (Action::Restore, "Restore a copy…")]
            {
                if ui.button(label).clicked() {
                    return Some(action);
                }
            }
            None
        })
        .inner?;
    let dialog = rfd::FileDialog::new();
    let file = match action {
        Action::Stage => dialog.set_title("Choose the original package or suite").add_filter("Package or suite", &["craftplugin"]),
        Action::Retire => dialog.set_title("Choose a staged copy").set_directory(folder).add_filter("Staged copy", &["craftplugin"]),
        Action::Restore => dialog.set_title("Choose a retired copy").set_directory(folder).add_filter("Retired copy", &["retired"]),
    }
    .pick_file()?;
    Some(Page::inspect(action, &file, folder))
}

impl Page {
    fn inspect(action: Action, file: &Path, folder: &Path) -> Self {
        match Proposal::inspect(action, file, folder) {
            Ok(proposal) => Self::Pending(Box::new(proposal)),
            Err(reason) => Self::Failed(reason),
        }
    }

    fn confirm(self, library: &mut Library) -> Self {
        let Self::Pending(proposal) = self else { return self };
        let Some(folder) = library.folder().map(Path::to_owned) else {
            return Self::Failed("Choose a library folder and review the file again.".into());
        };
        let digest = proposal.summary().digest.clone();
        match proposal.confirm(&digest) {
            Ok(summary) => Self::Complete(summary, library.start(folder).err()),
            Err(reason) => Self::Failed(reason),
        }
    }

    pub(super) fn show(self, ui: &mut Ui, library: &mut Library, focus: &mut bool) -> Option<Self> {
        let pending = matches!(self, Self::Pending(_));
        let back = ui.button(if pending { "Cancel" } else { "Back to library" });
        let entering = std::mem::take(focus);
        if entering {
            back.request_focus();
        }
        if back.clicked() || ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            *focus = true;
            ui.ctx().request_repaint();
            return None;
        }
        let mut area = egui::ScrollArea::vertical().id_salt("local-copy");
        if entering {
            area = area.vertical_scroll_offset(0.0);
        }
        let confirm = area
            .show(ui, |ui| {
                match &self {
                    Self::Pending(proposal) => {
                        ui.heading("Review local copy");
                        let summary = proposal.summary();
                        details(ui, summary);
                        if summary.action == Action::Stage {
                            ui.label("Studio also creates a hidden hard link in this folder to identify the managed copy.");
                        }
                        ui.label("The original stays in place. Existing files cannot be overwritten.");
                        return ui
                            .button(match summary.action {
                                Action::Stage => "Confirm stage",
                                Action::Retire => "Confirm retirement",
                                Action::Restore => "Confirm restore",
                            })
                            .clicked();
                    }
                    Self::Complete(summary, refresh_error) => {
                        ui.heading(match summary.action {
                            Action::Stage => "Copy staged",
                            Action::Retire => "Copy retired",
                            Action::Restore => "Copy restored",
                        });
                        if let Some(reason) = refresh_error {
                            ui.colored_label(ui.visuals().error_fg_color, format!("Could not refresh the library · {reason}"));
                        }
                        details(ui, summary);
                    }
                    Self::Failed(reason) => {
                        ui.heading("Could not manage this copy");
                        ui.colored_label(ui.visuals().error_fg_color, reason.as_str());
                    }
                }
                false
            })
            .inner;
        if confirm {
            *focus = true;
            ui.ctx().request_repaint();
            Some(self.confirm(library))
        } else {
            Some(self)
        }
    }
}

fn details(ui: &mut Ui, summary: &Summary) {
    ui.strong(match summary.action {
        Action::Stage => "Stage a separate copy in the library",
        Action::Retire => "Move the managed copy out of the package list",
        Action::Restore => "Return the retired copy to the package list",
    });
    ui.label("Off · Nothing is installed, enabled or run.");
    ui.label(format!("Source · {:?}", summary.source));
    ui.label(format!("Destination · {:?}", summary.destination));
    let [major, minor, patch] = summary.version;
    ui.label(format!("{} · v{major}.{minor}.{patch}", summary.id));
    ui.label(format!("Whole file SHA-256 · {}", summary.digest));
    ui.separator();
    ui.strong(format!("Entries in this file · {}", summary.entries.len()));
    for entry in &summary.entries {
        let [major, minor, patch] = entry.version;
        ui.label(format!("{} · v{major}.{minor}.{patch} · {} · Off", entry.id, entry.schema));
        ui.label(format!("SHA-256 · {}", entry.digest));
    }
}
