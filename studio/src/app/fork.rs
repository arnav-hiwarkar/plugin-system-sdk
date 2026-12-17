//! Stage a template copy without replacing the current draft until validation succeeds.
use super::{Artifact, Draft, Ui, egui};
use craft_plugin_review::{ControlKind, ControlView, Settings};

pub(super) struct Fork {
    template: Draft,
    id: String,
    bindings: Vec<String>,
    dial: Option<String>,
    error: Option<String>,
}

pub(super) enum Action {
    Stay,
    Back,
    Create(Draft),
}

impl Fork {
    pub fn new(template: Draft) -> Result<Self, String> {
        let controls = template.recipe()?.controls()?;
        // Leave compound controls and native Dialogue forms to the existing designer.
        let bindings = if matches!(template.settings, Settings::Dialogue { .. })
            || controls.iter().any(|c| matches!(c.style.view, ControlView::Pad | ControlView::Curve))
        {
            Vec::new()
        } else {
            controls.iter().filter(|c| c.kind == ControlKind::Continuous && c.style.view == ControlView::Auto).map(|c| c.label.clone()).collect()
        };
        Ok(Self { template, id: String::new(), bindings, dial: None, error: None })
    }

    pub fn dirty(&self) -> bool {
        !self.id.is_empty() || self.dial.is_some()
    }

    fn create(&self, current: &str) -> Result<Draft, String> {
        let id = self.id.trim();
        if id.is_empty() || id == current || id == self.template.id || id.starts_with("studio.example.") {
            return Err("Enter a new package ID in a namespace you own, different from the open draft and Studio examples.".into());
        }
        let mut draft = self.template.clone();
        draft.id = id.into();
        if let Some(label) = &self.dial {
            if !self.bindings.contains(label) {
                return Err("Choose a slider from this template.".into());
            }
            draft.layout.entry(label.clone()).or_default().view = ControlView::Dial;
            draft.api = draft.api.max([1, 36]);
        }
        Artifact::prepare(&draft)?;
        Ok(draft)
    }

    pub fn show(&mut self, ui: &mut Ui, current: &str) -> Action {
        ui.heading("Create from template");
        ui.label(format!("{} · {}", self.template.id, self.template.settings.operation().name()));
        let label = ui.label("New package ID · use a namespace you own");
        if ui.add(egui::TextEdit::singleline(&mut self.id).hint_text("org.example.sunset").char_limit(256)).labelled_by(label.id).changed() {
            self.error = None;
        }
        if !self.bindings.is_empty() {
            egui::ComboBox::from_label("Bind a dial to a slider").selected_text(self.dial.as_deref().unwrap_or("Keep template controls")).show_ui(
                ui,
                |ui| {
                    ui.selectable_value(&mut self.dial, None, "Keep template controls");
                    for name in &self.bindings {
                        ui.selectable_value(&mut self.dial, Some(name.clone()), name.as_str());
                    }
                },
            );
        }
        ui.label("Use Design controls to customize the panel. Save for editor… writes checked JSON and a matching package.");
        if ui.button("Create draft").clicked() {
            match self.create(current) {
                Ok(draft) => return Action::Create(draft),
                Err(e) => self.error = Some(e),
            }
        }
        if let Some(e) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, e.as_str());
        }
        if ui.button("Back to draft").clicked() { Action::Back } else { Action::Stay }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fork_keeps_program_and_binds_only_the_chosen_slider() {
        let template = Draft::read(include_bytes!("../../../examples/recipes/Harbor.json")).unwrap();
        let before = template.source().unwrap();
        let mut fork = Fork::new(template).unwrap();
        let current = "org.example.current";
        for id in ["", "not valid", "studio.example.harbor", current, "org.storytold.reserved"] {
            fork.id = id.into();
            assert!(fork.create(current).is_err());
        }
        fork.id = "org.example.evening".into();
        fork.dial = Some("Missing".into());
        assert!(fork.create(current).is_err());
        fork.dial = Some("Warm highlights".into());
        let copy = fork.create(current).unwrap();
        let artifact = Artifact::prepare(&copy).unwrap();
        assert_eq!(artifact.status.id, fork.id);
        let target = artifact.destinations.iter().find(|d| d.compatible.is_ok()).unwrap();
        let package = copy.recipe().unwrap().pack().unwrap();
        let pair = craft_ext::pair::check(&artifact.source, &package, target.editor).unwrap();
        assert_eq!(pair.status.digest, artifact.status.digest);
        assert!(!pair.status.enabled);
        assert!(craft_ext::pair::check(&before, &package, target.editor).is_err());
        assert_eq!(copy.program, fork.template.program);
        assert_eq!(fork.template.source().unwrap(), before);
        assert_eq!(
            artifact.controls.iter().filter(|c| c.style.view == ControlView::Dial).map(|c| c.label.as_str()).collect::<Vec<_>>(),
            ["Warm highlights"]
        );
    }
}
