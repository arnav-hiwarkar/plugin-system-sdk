//! Session-only inspection. No profile is passed to the suite builder or the host.
use craft_plugin_review::{
    contract::{MAX_PROFILE_BYTES, Profile},
    library::Descriptor,
};
use eframe::egui::Ui;
use rfd::FileDialog;
use std::{fs, io::Read, path::Path};

#[derive(Default)]
pub(super) struct Simulation {
    active: Option<Profile>,
    error: Option<String>,
}

fn load(path: &Path) -> Result<Profile, String> {
    let metadata = fs::metadata(path).map_err(|e| e.to_string())?;
    if !metadata.is_file() {
        return Err("Choose a regular JSON file.".into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path).map_err(|e| e.to_string())?.take(MAX_PROFILE_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() > MAX_PROFILE_BYTES {
        return Err(format!("Profiles must fit in {MAX_PROFILE_BYTES} bytes."));
    }
    Profile::read(&bytes)
}

fn verdict(info: &Descriptor, profile: &Profile) -> String {
    let host = profile.host;
    match info.compatibility_with(profile, &Default::default()) {
        Err(reason) => format!("{host:?} · Refused · {reason}"),
        Ok(notes) if notes.is_empty() => {
            format!("{host:?} · Compatible · The profile meets the entry’s requirements.")
        }
        Ok(notes) => format!("{host:?} · Fallback · {}", notes.join(" ")),
    }
}

impl Simulation {
    fn choose(&mut self, path: &Path) {
        // A failed replacement clears stale results so they cannot be mistaken for the new report.
        *self = match load(path) {
            Ok(profile) => Self { active: Some(profile), error: None },
            Err(error) => Self { active: None, error: Some(error) },
        };
    }

    pub(super) fn show(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("Simulate host profile…").clicked()
                && let Some(path) = FileDialog::new().add_filter("Host profile", &["json"]).pick_file()
            {
                self.choose(&path);
                ui.ctx().request_repaint();
            }
            if (self.active.is_some() || self.error.is_some()) && ui.button("Clear simulation").clicked() {
                *self = Self::default();
                ui.ctx().request_repaint();
            }
        });
        if let Some(profile) = &self.active {
            let [major, minor] = profile.recipe_api;
            ui.label(format!("Simulating {:?} · Recipe API {major}.{minor} · {} capabilities", profile.host, profile.capabilities.len()));
            ui.label("SDK support only. This does not check GPU availability or grant access.");
        }
        if let Some(error) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, format!("Simulation off. Could not load profile. {error}"));
        }
    }

    pub(super) fn report(&self, ui: &mut Ui, info: &Descriptor) {
        let Some(profile) = &self.active else { return };
        ui.strong(verdict(info, profile));
        let mut requirements = info.contract.summary();
        if let Some([major, minor]) = info.contract.recipe_api {
            requirements.push_str(&format!(" · Recipe API {major}.{minor}"));
        }
        ui.label(format!("Requirements · {requirements}"));
        if let Some(editing) = info.editing_with(profile, &Default::default()) {
            ui.label(format!("Saved editing · {}", editing.summary()));
        } else if info.contract.saved_schema.is_none() {
            ui.label("No saved-state editor declared.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use craft_plugin_review::{Review, library::Host};

    #[test]
    fn optional_preview_loss_is_distinct_from_missing_required_optics() {
        let mut review = Review::default();
        review.import(include_bytes!("../../../../examples/recipes/Aureole.craftplugin")).unwrap();
        let info = review.descriptor().unwrap();
        let mut profile = Profile::current(Host::EffectCraft);
        profile.capabilities.remove("gpu.preview");
        let fallback = verdict(&info, &profile);
        assert!(fallback.contains("Fallback") && fallback.contains("gpu.preview"), "{fallback}");
        profile.capabilities.remove("image.optics");
        let refusal = verdict(&info, &profile);
        assert!(refusal.contains("Refused") && refusal.contains("image.optics"), "{refusal}");
        assert!(!info.status.enabled);
    }

    #[test]
    fn changing_profiles_never_edits_the_suite_and_invalid_replacements_clear_results() {
        let (folder, paths) = super::super::tests::files();
        let mut designer = super::super::Designer::new();
        designer.identity.id = "studio.example.check".into();
        designer.identity.title = "Check".into();
        designer.add(&paths).unwrap();
        let output = folder.join("check.craftplugin");
        designer.save(&output).unwrap();
        let path = folder.join("profile.json");
        for (host, expected) in [(Host::FilmCraft, "Compatible"), (Host::PhotoCraft, "Refused")] {
            fs::write(&path, serde_json::to_vec(&Profile::current(host)).unwrap()).unwrap();
            designer.simulation.choose(&path);
            let profile = designer.simulation.active.as_ref().unwrap();
            for member in &designer.members {
                let result = verdict(&member.info, profile);
                assert!(result.contains(expected), "{result}");
                assert!(!member.info.status.enabled);
            }
            assert!(!designer.dirty());
            designer.prepared = None;
            assert_eq!(designer.prepare().unwrap(), fs::read(&output).unwrap().as_slice());
        }
        let mut older = Profile::current(Host::FilmCraft);
        older.capabilities.remove("package.suite");
        assert!(verdict(&designer.members[0].info, &older).contains("package.suite"));
        let mut oversized = serde_json::to_vec(&Profile::current(Host::FilmCraft)).unwrap();
        oversized.resize(MAX_PROFILE_BYTES + 1, b' ');
        for invalid in [b"{}".to_vec(), oversized] {
            designer.simulation.active = Some(Profile::current(Host::FilmCraft));
            fs::write(&path, invalid).unwrap();
            designer.simulation.choose(&path);
            assert!(designer.simulation.active.is_none());
            assert!(designer.simulation.error.is_some());
            assert!(!designer.dirty());
        }
        fs::remove_dir_all(folder).unwrap();
    }
}
