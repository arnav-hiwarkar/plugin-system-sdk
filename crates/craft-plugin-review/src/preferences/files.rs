//! Review-scoped preset files. Only the native host can answer a picker request.
use super::{MAX_BYTES, apply, encode};
use crate::{
    Control, Status,
    output::{self, Destination},
};
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, Weak},
};

const EXPIRED: &str = "The package or draft changed. Choose the preset file again.";
const INPUT: &str = "Choose one regular local preset JSON file up to 8 KiB.";
const CHANGED: &str = "The chosen file changed. Select it again.";

#[derive(Clone, Debug)]
pub struct Picker {
    id: Weak<()>,
    saving: bool,
}

impl Picker {
    pub fn saving(&self) -> bool {
        self.saving
    }

    pub fn live(&self) -> bool {
        self.id.strong_count() != 0
    }
}

#[derive(Debug)]
enum Step {
    Pick { id: Arc<()>, saving: bool },
    Write(Destination),
    Read(PathBuf, fs::Metadata),
    Review { path: PathBuf, after: Vec<f32>, differences: Vec<String> },
}

#[derive(Debug)]
struct Decision {
    package: Status,
    before: Vec<f32>,
    bindings: Vec<Control>,
    step: Step,
}

#[derive(Default, Debug)]
pub struct Files {
    pending: Option<Decision>,
    message: Option<String>,
    feedback_draft: Option<(Status, Vec<f32>)>,
}

#[derive(Default)]
pub struct Response {
    pub changed: bool,
    pub picker: Option<Picker>,
}

fn input(path: &Path) -> Result<fs::Metadata, String> {
    let metadata = fs::symlink_metadata(path).map_err(|_| INPUT)?;
    if !metadata.is_file() || metadata.len() > MAX_BYTES as u64 {
        return Err(INPUT.into());
    }
    Ok(metadata)
}

fn read(path: &Path, selected: &fs::Metadata) -> Result<String, String> {
    let current = |meta: &fs::Metadata| meta.is_file() && output::same_file(selected, meta) && output::unchanged(selected, meta);
    if !current(&input(path)?) {
        return Err(CHANGED.into());
    }
    let mut file = File::open(path).map_err(|_| INPUT)?;
    if !current(&file.metadata().map_err(|_| INPUT)?) {
        return Err(CHANGED.into());
    }
    let mut json = String::new();
    (&mut file).take(MAX_BYTES as u64 + 1).read_to_string(&mut json).map_err(|_| INPUT)?;
    if json.len() as u64 != selected.len() || !current(&file.metadata().map_err(|_| INPUT)?) || !current(&input(path)?) {
        return Err(CHANGED.into());
    }
    Ok(json)
}

impl Files {
    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }

    fn feedback(&mut self, message: &str, status: &Status, values: &[f32]) {
        self.feedback_draft = Some((status.clone(), values.to_vec()));
        self.message = Some(message.into());
    }

    /// Discard any pending choice, including late picker replies. Does not change the draft.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn request(&mut self, saving: bool, status: &Status, controls: &[Control], values: &[f32]) -> Result<Picker, String> {
        if self.pending.is_some() {
            return Err("Finish or cancel the previous preset choice.".into());
        }
        encode(status, controls, values)?;
        let id = Arc::new(());
        let picker = Picker { id: Arc::downgrade(&id), saving };
        self.pending =
            Some(Decision { package: status.clone(), before: values.to_vec(), bindings: controls.to_vec(), step: Step::Pick { id, saving } });
        self.message = None;
        self.feedback_draft = None;
        Ok(picker)
    }

    /// Retry an unanswered native dialog without replacing its ownership token.
    pub fn retry(&self) -> Option<Picker> {
        let Step::Pick { id, saving } = &self.pending.as_ref()?.step else { return None };
        Some(Picker { id: Arc::downgrade(id), saving: *saving })
    }

    /// Consume a matching native picker reply once. Capture metadata only.
    pub fn selected(&mut self, picker: Picker, path: &Path) -> Result<(), String> {
        let Some(Decision { step: Step::Pick { id, saving }, .. }) = &self.pending else { return Err(EXPIRED.into()) };
        if *saving != picker.saving || !picker.id.ptr_eq(&Arc::downgrade(id)) {
            return Err(EXPIRED.into());
        }
        let mut decision = self.pending.take().ok_or(EXPIRED)?;
        if !path.is_absolute() || !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("json")) {
            return Err("Choose an absolute path ending in .json.".into());
        }
        decision.step = if picker.saving {
            if !matches!(fs::symlink_metadata(path), Err(error) if error.kind() == std::io::ErrorKind::NotFound) {
                return Err("Choose an unused filename. Presets never replace existing files.".into());
            }
            Step::Write(Destination::capture(path)?)
        } else {
            Step::Read(path.to_owned(), input(path)?)
        };
        self.pending = Some(decision);
        Ok(())
    }

    /// Perform one user-confirmed step. Reading never applies the preset.
    pub fn confirm(&mut self, status: &Status, controls: &[Control], values: &mut [f32]) -> Result<bool, String> {
        let mut decision = self.pending.take().ok_or(EXPIRED)?;
        if &decision.package != status || decision.before.as_slice() != values || decision.bindings.as_slice() != controls {
            return Err(EXPIRED.into());
        }
        match decision.step {
            Step::Pick { .. } => Err(EXPIRED.into()),
            Step::Write(destination) => {
                let bytes = encode(status, controls, values)?;
                destination.stage(bytes.as_bytes(), || Ok(()))?.publish()?;
                self.feedback("Preset saved.", status, values);
                Ok(false)
            }
            Step::Read(path, selected) => {
                let json = read(&path, &selected)?;
                let mut after = values.to_vec();
                if !apply(status, controls, &mut after, &json)? {
                    self.feedback("The preset matches this draft.", status, values);
                    return Ok(false);
                }
                let differences = values
                    .iter()
                    .zip(&after)
                    .enumerate()
                    .filter(|(_, (a, b))| a != b)
                    .map(|(i, (a, b))| {
                        let name = controls.get(i).map(|c| c.label.clone()).unwrap_or_else(|| {
                            let index = i - controls.len();
                            format!("Color {} {}", 1 + index / 3, ["R", "G", "B"][index % 3])
                        });
                        format!("{name}  {a} → {b}")
                    })
                    .collect();
                decision.step = Step::Review { path, after, differences };
                self.pending = Some(decision);
                Ok(false)
            }
            Step::Review { after, .. } => {
                // Recheck current bindings before copying a single value.
                let json = encode(status, controls, &after)?;
                let changed = apply(status, controls, values, &json)?;
                self.feedback("Preset loaded into the draft. Preview before applying.", status, values);
                Ok(changed)
            }
        }
    }

    #[doc(hidden)]
    pub fn display(&mut self, status: &Status, values: &[f32]) -> (&str, Option<&Path>, &[String]) {
        if self.feedback_draft.as_ref().is_some_and(|(package, draft)| package != status || draft.as_slice() != values) {
            self.feedback_draft = None;
            self.message = None;
        }
        if self.pending.as_ref().is_some_and(|d| &d.package != status || d.before != values) {
            self.reset();
            self.message = Some(EXPIRED.into());
        }
        match self.pending.as_ref().map(|d| &d.step) {
            None => ("", None, &[]),
            Some(Step::Pick { .. }) => ("Choosing a preset file…", None, &[]),
            Some(Step::Write(destination)) => ("Save new preset", Some(destination.path()), &[]),
            Some(Step::Read(path, _)) => ("Read preset once", Some(path), &[]),
            Some(Step::Review { path, differences, .. }) => ("Use reviewed settings", Some(path), differences),
        }
    }

    #[doc(hidden)]
    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    #[doc(hidden)]
    pub fn report(&mut self, reason: String) {
        self.message = Some(reason);
    }
}

#[macro_export]
macro_rules! preset_files {
    ($ui:expr, $files:expr, $status:expr, $controls:expr, $values:expr $(,)?) => {{
        fn draw_files(
            ui: &mut egui::Ui,
            files: &mut $crate::preferences::files::Files,
            status: &$crate::Status,
            controls: &[$crate::Control],
            values: &mut [f32],
        ) -> $crate::preferences::files::Response {
            let mut result = $crate::preferences::files::Response::default();
            if values.is_empty() {
                files.reset();
                return result;
            }
            let (label, path, edits) = files.display(status, values);
            if label.is_empty() {
                let mut save = None;
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Load preset…").clicked() {
                        save = Some(false);
                    }
                    if ui.button("Save preset…").clicked() {
                        save = Some(true);
                    }
                });
                if let Some(saving) = save {
                    match files.request(saving, status, controls, values) {
                        Ok(picker) => result.picker = Some(picker),
                        Err(error) => files.report(error),
                    }
                }
            } else {
                let mut cancel = false;
                let mut retry = false;
                let mut confirm = false;
                if let Some(path) = path {
                    ui.monospace(path.display().to_string());
                    if edits.is_empty() {
                        ui.label("One local JSON file with the package identity, numbers and colors, including hidden rows.");
                    } else {
                        ui.label("Changes to this draft only, using the snapshot just read");
                        for change in edits {
                            ui.label(change);
                        }
                    }
                } else {
                    ui.label(label);
                }
                ui.horizontal_wrapped(|ui| {
                    cancel = ui.button("Cancel preset").clicked();
                    retry = path.is_none() && ui.button("Retry picker").clicked();
                    confirm = path.is_some() && ui.button(label).clicked();
                });
                if cancel {
                    files.reset();
                } else if retry {
                    result.picker = files.retry();
                } else if confirm {
                    match files.confirm(status, controls, values) {
                        Ok(changed) => result.changed = changed,
                        Err(error) => files.report(error),
                    }
                }
            }
            if let Some(message) = files.message() {
                ui.label(message);
            }
            result
        }
        draw_files($ui, $files, $status, $controls, $values)
    }};
}
