//! Inspection owns no document, preview, grant or persistent review session.
mod compare;
mod copies;

use craft_plugin_review::{
    Review, Template,
    library::{Action, Descriptor, Entry, Host, Library},
};
use eframe::egui::{self, Ui};

#[derive(Default)]
pub(super) struct Browser {
    library: Library,
    copy: Option<copies::Page>,
    visible: bool,
    focus_back: bool,
    focus_button: bool,
    inspection: Option<Result<Inspection, String>>,
}

struct Inspection {
    entry: Entry,
    comparison: Option<Result<compare::Summary, String>>,
    example: Option<Template>,
}

impl Inspection {
    fn read(entry: &Entry) -> Result<Self, String> {
        let mut review = Review::default();
        entry.open(&mut review)?;
        let example = matching_example(&entry.descriptor);
        Ok(Self { entry: entry.clone(), example, comparison: None })
    }

    fn show(&mut self, ui: &mut Ui) {
        let d = &self.entry.descriptor;
        let [major, minor, patch] = d.status.version;
        ui.heading(&d.title);
        ui.label(format!("{} · {} · v{major}.{minor}.{patch} · Off", d.operation, d.status.id));
        compare::panel(ui, &self.entry, &mut self.comparison);
        ui.label(format!("{} · SHA-256 {}", d.status.schema, d.status.digest));
        ui.strong("Requested access");
        ui.label(&d.permission);
        ui.label(&d.detail);
        ui.label(d.contract.summary());
        if let Some(example) = self.example {
            ui.separator();
            ui.strong(format!("Bundled example · {}", example.name));
            ui.label(example.description);
            if let Some(host) = example.showcase {
                ui.label(format!("{host} showcase"));
            }
        }
        ui.separator();
        ui.strong("Where to review");
        for target in &d.targets {
            ui.group(|ui| {
                ui.strong(format!("{:?} · {:?}", target.host, target.route));
                if let Some(reason) = &target.refusal {
                    ui.colored_label(ui.visuals().warn_fg_color, format!("Unsupported · {reason}"));
                } else {
                    ui.label(&target.menu);
                    ui.label(&target.selection);
                }
            });
        }
    }
}

// A familiar ID alone does not establish that the bytes belong to an example.
fn matching_example(d: &Descriptor) -> Option<Template> {
    Template::by_digest(&d.status.digest).map(|info| info.template)
}

impl Browser {
    pub(super) fn visible(&self) -> bool {
        self.visible
    }

    pub(super) fn button(&mut self, ui: &mut Ui) -> bool {
        let button = ui.button("Package library…");
        if std::mem::take(&mut self.focus_button) {
            button.request_focus();
        }
        if button.clicked() {
            self.visible = true;
            self.focus_back = true;
        }
        self.visible
    }

    fn inspect(&mut self, entry: &Entry) {
        self.inspection = None;
        self.inspection = Some(Inspection::read(entry));
        self.focus_back = true;
    }

    pub(super) fn show(&mut self, ui: &mut Ui) {
        if let Some(page) = self.copy.take() {
            self.copy = page.show(ui, &mut self.library, &mut self.focus_back);
            return;
        }
        let back = ui.button(if self.inspection.is_some() { "Back to library" } else { "Back to draft" });
        let entering = std::mem::take(&mut self.focus_back);
        if entering {
            back.request_focus();
        }
        if back.clicked() || ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            if self.inspection.take().is_some() {
                self.focus_back = true;
            } else {
                self.library.cancel_scan();
                self.visible = false;
                self.focus_button = true;
            }
            ui.ctx().request_repaint();
            return;
        }
        ui.heading("Package library");
        ui.label("Packages stay off. Your draft stays open and unchanged.");
        if let Some(result) = &mut self.inspection {
            let mut area = egui::ScrollArea::vertical().id_salt("inspection");
            if entering {
                area = area.vertical_scroll_offset(0.0);
            }
            area.show(ui, |ui| match result {
                Ok(item) => item.show(ui),
                Err(reason) => {
                    ui.colored_label(ui.visuals().error_fg_color, reason.as_str());
                }
            });
            return;
        }
        let action = egui::ScrollArea::vertical()
            .id_salt("library")
            .show(ui, |ui| {
                if let Some(page) = copies::choose(ui, self.library.folder()) {
                    self.copy = Some(page);
                    self.focus_back = true;
                    ui.ctx().request_repaint();
                    return None;
                }
                craft_plugin_review::library_panel!(ui, &mut self.library, Host::Studio, &[])
            })
            .inner;
        match action {
            Some(Action::ChooseFolder) => {
                if let Some(folder) = rfd::FileDialog::new().pick_folder()
                    && let Err(reason) = self.library.start(folder)
                {
                    self.inspection = Some(Err(reason));
                    self.focus_back = true;
                }
            }
            Some(Action::Review(entry)) => self.inspect(&entry),
            None => return,
        }
        ui.ctx().request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspecting_a_member_keeps_its_suite_origin_and_reader_requirement() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/suites");
        let catalog = craft_plugin_review::library::Catalog::scan(&dir, || false).unwrap();
        let entry = catalog.entries.iter().find(|e| e.descriptor.status.id == "studio.example.aureole").unwrap();
        let shown = Inspection::read(entry).unwrap();
        assert_eq!(shown.entry.descriptor.contract.required()["package.suite"], 1);
        assert!(shown.entry.descriptor.detail.contains(&entry.suite.as_ref().unwrap().id));
        assert!(!shown.entry.descriptor.status.enabled);
    }

    #[test]
    fn inspection_rechecks_bytes_and_replaces_previous_results() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/recipes/Aureole.craftplugin");
        let mut review = Review::default();
        review.import_file(&path).unwrap();
        let mut entry = Entry { path, descriptor: review.descriptor().unwrap(), suite: None, conflict: false };
        let mut browser = Browser::default();
        browser.inspect(&entry);
        let inspection = browser.inspection.as_ref().unwrap().as_ref().unwrap();
        assert!(!inspection.entry.descriptor.status.enabled);
        assert_eq!(inspection.example.unwrap().name, "Aureole");
        entry.descriptor.status.digest.clear();
        assert!(matching_example(&entry.descriptor).is_none());
        browser.inspect(&entry);
        assert!(matches!(browser.inspection, Some(Err(_))));
    }
}
