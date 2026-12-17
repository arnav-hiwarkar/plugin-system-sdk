mod profile;

use craft_ext::{suite, tool::target_line};
use craft_plugin_review::{Review, library::Descriptor, suite::Suite};
use eframe::egui::{self, Ui};
use rfd::FileDialog;
use std::path::{Path, PathBuf};

const LIMIT: usize = 16;

struct Member {
    bytes: Vec<u8>,
    info: Descriptor,
}

#[derive(Clone, PartialEq, Eq)]
struct Identity {
    id: String,
    title: String,
    version: [u32; 3],
}

pub(super) struct Designer {
    identity: Identity,
    members: Vec<Member>,
    baseline: (Identity, Vec<String>),
    prepared: Option<Result<Vec<u8>, String>>,
    add_error: Option<String>,
    notice: Option<Result<String, String>>,
    leaving: bool,
    simulation: profile::Simulation,
}

enum Edit {
    Move(usize, usize),
    Remove(usize),
}

impl Designer {
    pub(super) fn new() -> Self {
        let identity = Identity { id: String::new(), title: String::new(), version: [1, 0, 0] };
        Self {
            baseline: (identity.clone(), Vec::new()),
            identity,
            members: Vec::new(),
            prepared: None,
            add_error: None,
            notice: None,
            leaving: false,
            simulation: profile::Simulation::default(),
        }
    }

    fn digests(&self) -> impl Iterator<Item = &String> {
        self.members.iter().map(|m| &m.info.status.digest)
    }

    pub(super) fn dirty(&self) -> bool {
        self.identity != self.baseline.0 || self.digests().ne(&self.baseline.1)
    }

    fn changed(&mut self) {
        self.prepared = None;
        self.notice = None;
        self.add_error = None;
    }

    fn add(&mut self, paths: &[PathBuf]) -> Result<(), String> {
        if paths.len() > LIMIT - self.members.len() {
            return Err("A suite holds at most 16 packages.".into());
        }
        // Stage a whole picker selection before changing the reviewed list.
        let mut staged: Vec<Member> = Vec::new();
        for path in paths {
            let bytes = suite::member(path)?;
            let mut review = Review::default();
            let status = review.import(&bytes)?;
            if self.members.iter().chain(&staged).any(|m| m.info.status.id == status.id) {
                return Err(format!("Package {} is already in the selection.", status.id));
            }
            let mut info = review.descriptor()?;
            info.contract.in_suite();
            staged.push(Member { bytes, info });
        }
        self.members.extend(staged);
        self.changed();
        Ok(())
    }

    fn edit(&mut self, edit: Edit) {
        match edit {
            Edit::Move(from, to) => self.members.swap(from, to),
            Edit::Remove(index) => {
                self.members.remove(index);
            }
        }
        self.changed();
    }

    fn prepare(&mut self) -> Result<&[u8], &String> {
        self.prepared
            .get_or_insert_with(|| {
                if self.members.len() < 2 {
                    return Err("Add at least two packages.".into());
                }
                let members: Vec<_> = self.members.iter().map(|m| m.bytes.clone()).collect();
                let Identity { id, title, version } = &self.identity;
                Suite::build(id, title, *version, &members)
            })
            .as_deref()
    }

    fn save(&mut self, path: &Path) -> Result<String, String> {
        let digest = suite::save(path, self.prepare().map_err(String::clone)?)?;
        self.baseline = (self.identity.clone(), self.digests().cloned().collect());
        Ok(format!("Saved {} · {digest}", path.display()))
    }

    pub(super) fn show(&mut self, ui: &mut Ui) -> bool {
        ui.heading("Build suite");
        if self.leaving {
            ui.label("Discard unsaved suite changes?");
            if ui.button("Keep editing").clicked() {
                self.leaving = false;
            }
            return ui.button("Discard suite changes").clicked();
        }
        if ui.button("Back to recipe").clicked() {
            self.leaving = self.dirty();
            ui.ctx().request_repaint();
            return !self.leaving;
        }
        let before = self.identity.clone();
        ui.horizontal_wrapped(|ui| {
            let id = ui.label("Suite ID you own").id;
            ui.add(egui::TextEdit::singleline(&mut self.identity.id).char_limit(256)).labelled_by(id);
            let title = ui.label("Title").id;
            ui.add(egui::TextEdit::singleline(&mut self.identity.title).char_limit(256)).labelled_by(title);
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Version");
            for (name, part) in ["Major", "Minor", "Patch"].into_iter().zip(&mut self.identity.version) {
                let label = ui.label(name).id;
                ui.add(egui::DragValue::new(part)).labelled_by(label);
            }
        });
        if self.identity != before {
            self.changed();
        }
        ui.separator();
        ui.label("Choose 2–16 distinct native packages. No nested suites. The complete suite must fit in 64 KiB.");
        if ui.add_enabled(self.members.len() < LIMIT, egui::Button::new("Add packages…")).clicked()
            && let Some(paths) = FileDialog::new().add_filter("Native packages", &["craftplugin"]).pick_files()
            && let Err(error) = self.add(&paths)
        {
            self.add_error = Some(format!("Nothing added. {error}"));
        }
        ui.strong(format!("{} packages · {}", self.members.len(), if self.dirty() { "Unsaved changes" } else { "No unsaved changes" }));
        if let Some(error) = &self.add_error {
            ui.colored_label(ui.visuals().error_fg_color, error.as_str());
        }
        self.simulation.show(ui);
        let count = self.members.len();
        for (index, member) in self.members.iter().enumerate() {
            if let Some(edit) = row(ui, &member.info, index, count, &self.simulation) {
                self.edit(edit);
                ui.ctx().request_repaint();
                return false;
            }
        }
        ui.separator();
        match self.prepare() {
            Err(error) => {
                ui.label(error.as_str());
            }
            Ok(bytes) => {
                ui.label(format!("{} bytes · Saving grants no access. Choose a new .craftplugin filename.", bytes.len()));
                if ui.button("Save suite as…").clicked()
                    && let Some(path) = FileDialog::new().set_file_name(format!("{}.craftplugin", self.identity.id)).save_file()
                {
                    self.notice = Some(self.save(&path));
                    ui.ctx().request_repaint();
                }
            }
        }
        if let Some(result) = &self.notice {
            match result {
                Ok(message) => {
                    ui.label(message.as_str());
                }
                Err(error) => {
                    ui.colored_label(ui.visuals().error_fg_color, error.as_str());
                }
            }
        }
        false
    }
}

fn row(ui: &mut Ui, info: &Descriptor, index: usize, count: usize, simulation: &profile::Simulation) -> Option<Edit> {
    let mut edit = None;
    ui.group(|ui| {
        let [major, minor, patch] = info.status.version;
        let heading = ui.strong(format!("{}. {} · {} {major}.{minor}.{patch}", index + 1, info.title, info.status.id)).id;
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(index > 0, egui::Button::new("Up")).labelled_by(heading).clicked() {
                edit = Some(Edit::Move(index, index - 1));
            }
            if ui.add_enabled(index + 1 < count, egui::Button::new("Down")).labelled_by(heading).clicked() {
                edit = Some(Edit::Move(index, index + 1));
            }
            if ui.button("Remove").labelled_by(heading).clicked() {
                edit = Some(Edit::Remove(index));
            }
        });
        ui.label(format!("{} · Permission · {}", info.operation, info.permission));
        simulation.report(ui, info);
        for target in &info.targets {
            ui.label(target_line(target));
        }
    });
    edit
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, time::SystemTime};

    pub(super) fn files() -> (PathBuf, [PathBuf; 2]) {
        let folder = std::env::temp_dir().join(format!(
            "studio-suite-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos()
        ));
        fs::create_dir(&folder).unwrap();
        let paths = ["studio.example.first", "studio.example.second"].map(|id| {
            let path = folder.join(format!("{id}.craftplugin"));
            fs::write(&path, craft_ext::tool::starter("audio", id).unwrap().pack().unwrap()).unwrap();
            path
        });
        (folder, paths)
    }

    #[test]
    fn rejected_batch_preserves_selection_and_dirty_state() {
        let (folder, [first, second]) = files();
        let mut designer = Designer::new();
        assert!(designer.add(&[first.clone(), first.clone()]).is_err());
        assert!(!designer.dirty());
        designer.add(std::slice::from_ref(&first)).unwrap();
        assert!(designer.dirty());
        assert!(designer.add(&[second, first]).is_err());
        assert_eq!(designer.members.len(), 1);
        assert!(designer.prepare().is_err());
        designer.edit(Edit::Remove(0));
        assert!(!designer.dirty());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn save_uses_reviewed_bytes_in_display_order_and_never_overwrites() {
        let (folder, paths) = files();
        let mut designer = Designer::new();
        designer.identity = Identity { id: "studio.example.collection".into(), title: "Collection".into(), version: [2, 1, 0] };
        designer.add(&paths).unwrap();
        let original = fs::read(&paths[0]).unwrap();
        fs::remove_file(&paths[0]).unwrap();
        designer.prepare().unwrap();
        designer.edit(Edit::Move(1, 0));
        let output = folder.join("collection.craftplugin");
        designer.save(&output).unwrap();
        assert!(!designer.dirty());
        assert!(designer.save(&output).is_err());
        assert!(!designer.dirty());
        let suite = Suite::open(&output).unwrap();
        assert_eq!(suite.version, designer.identity.version);
        assert_eq!(suite.entries()[0].status.id, "studio.example.second");
        assert_eq!(suite.member("studio.example.first").unwrap(), original.as_slice());
        assert!(designer.add(std::slice::from_ref(&output)).is_err());
        assert!(!designer.dirty());
        designer.edit(Edit::Move(0, 1));
        assert!(designer.dirty());
        assert!(designer.save(&output).is_err());
        assert!(designer.dirty());
        assert_eq!(Suite::open(&output).unwrap().digest, suite.digest);
        designer.edit(Edit::Move(1, 0));
        assert!(!designer.dirty());
        designer.identity.title.push_str(" revised");
        assert!(designer.dirty());
        fs::remove_dir_all(folder).unwrap();
    }
}
