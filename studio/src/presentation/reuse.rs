//! A donor supplies presentation only. All bindings and values stay in the current draft.
use super::{Control, ControlStyle, Draft};
use craft_plugin_review::glow::MAX_PACKAGE_BYTES;

pub(super) struct Proposal {
    name: String,
    rows: Vec<Row>,
}

struct Row {
    label: String,
    style: ControlStyle,
    target: Option<usize>,
}

impl Proposal {
    pub fn open(controls: &[Control]) -> Result<Option<Self>, String> {
        let Some(path) =
            rfd::FileDialog::new().set_title("Reuse a panel layout").add_filter("Recipe or package", &["json", "craftplugin"]).pick_file()
        else {
            return Ok(None);
        };
        let bytes = craft_ext::bounded(&path, MAX_PACKAGE_BYTES).map_err(|e| e.to_string())?;
        Self::from_donor(&Draft::donor(&bytes)?, controls).map(Some)
    }

    fn from_donor(donor: &Draft, controls: &[Control]) -> Result<Self, String> {
        let rows: Vec<_> = donor
            .recipe()?
            .controls()?
            .into_iter()
            .filter(|c| c.style != ControlStyle::default())
            .map(|c| {
                let target =
                    controls.iter().position(|other| other.label == c.label && other.kind == c.kind && other.min == c.min && other.max == c.max);
                Row { label: c.label, style: c.style, target }
            })
            .collect();
        if rows.is_empty() {
            return Err("This recipe has no custom layout. Choose one with styled controls.".into());
        }
        Ok(Self { name: donor.id.clone(), rows })
    }

    pub fn review(&mut self, ui: &mut eframe::egui::Ui, controls: &[Control]) -> bool {
        let mut changed = false;
        use eframe::egui;
        ui.strong(format!("Layout from {}", self.name));
        ui.label("Choose which styles to replace. Exact names, types and ranges are matched for you. Values and program stay unchanged.");
        ui.weak("Visibility rules still use the original switch names. Pads and curves use the destination axes.");
        for (i, row) in self.rows.iter_mut().enumerate() {
            ui.push_id(i, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let before = row.target;
                    ui.label(&row.label);
                    ui.weak(format!("{:?}", row.style.view));
                    egui::ComboBox::from_id_salt("target").selected_text(row.target.map_or("Skip", |n| controls[n].label.as_str())).show_ui(
                        ui,
                        |ui| {
                            ui.selectable_value(&mut row.target, None, "Skip");
                            for (index, control) in controls.iter().enumerate() {
                                ui.selectable_value(&mut row.target, Some(index), &control.label);
                            }
                        },
                    );
                    changed |= before != row.target;
                });
                ui.collapsing("Compare styles", |ui| {
                    if let Some(i) = row.target {
                        ui.strong(format!("Current · {}", controls[i].label));
                        describe(ui, &controls[i].style);
                    }
                    ui.strong(format!("Incoming · {}", row.label));
                    describe(ui, &row.style);
                });
            });
        }
        changed
    }

    pub fn proposed(&self, controls: &[Control]) -> Result<Vec<Control>, String> {
        let mut next = controls.to_vec();
        let mut assigned = std::collections::BTreeSet::new();
        for row in &self.rows {
            if let Some(i) = row.target {
                let dest = next.get_mut(i).ok_or("Choose an existing control.")?;
                if !assigned.insert(i) {
                    return Err(format!("Choose only one style for {}.", dest.label));
                }
                dest.style.clone_from(&row.style);
            }
        }
        if assigned.is_empty() {
            return Err("Select a destination for at least one style.".into());
        }
        if next == controls {
            return Err("The selected styles already match.".into());
        }
        Ok(next)
    }
}

fn describe(ui: &mut eframe::egui::Ui, style: &ControlStyle) {
    if style == &ControlStyle::default() {
        ui.label("Automatic · no custom style");
        return;
    }
    if let Ok(serde_json::Value::Object(fields)) = serde_json::to_value(style) {
        for (name, value) in fields {
            let value = match value {
                serde_json::Value::String(s) => s,
                other => other.to_string(),
            };
            ui.label(format!("{} · {value}", name.replace('_', " ")));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{document::Artifact, presentation::Editor};

    #[test]
    fn selective_reuse_preserves_values_program_and_unmatched_styles() {
        let donor = Draft::read(include_bytes!("../../../examples/recipes/Chromapath.json")).unwrap();
        let mut draft = donor.clone();
        draft.id = "studio.example.other".into();
        draft.layout.clear();
        draft.set_default(0, 0.25).unwrap();
        let editor = Editor::new(&draft, &Artifact::prepare(&draft).unwrap());
        let mut plan = Proposal::from_donor(&donor, &editor.controls).unwrap();
        plan.rows[0].target = None;
        let proposed = plan.proposed(&editor.controls).unwrap();
        let next = editor.candidate(&draft, &proposed).unwrap();
        Artifact::prepare(&next).unwrap();
        assert_eq!(next.program, draft.program);
        assert_eq!(next.id, draft.id);
        assert!(!next.layout.contains_key("First X"));
        assert_eq!(next.layout["Tint X"], donor.layout["Tint X"]);
        assert!(draft.layout.is_empty());
    }

    #[test]
    fn duplicate_or_incompatible_targets_leave_the_editor_intact() {
        let draft = Draft::read(include_bytes!("../../../examples/recipes/Chromapath.json")).unwrap();
        let editor = Editor::new(&draft, &Artifact::prepare(&draft).unwrap());
        let mut plan = Proposal::from_donor(&draft, &editor.controls).unwrap();
        let toggle = editor.controls.iter().position(|c| c.label == "Reverse").unwrap();
        plan.rows[0].target = Some(toggle);
        assert!(plan.proposed(&editor.controls).is_err());
        for row in &mut plan.rows[1..] {
            row.target = None;
        }
        let invalid = plan.proposed(&editor.controls).unwrap();
        assert!(editor.candidate(&draft, &invalid).and_then(|d| Artifact::prepare(&d)).is_err());
        assert_eq!(editor.controls, draft.recipe().unwrap().controls().unwrap());
    }
}
