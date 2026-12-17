use craft_plugin_review::{
    Review,
    field::{audio::Stage, cues::OnsetControls, frames::Wipe, rig::Bend},
    glow::MAX_PACKAGE_BYTES,
    library::Descriptor,
    tool::{Command, Tool},
};
use eframe::egui::{self, Ui};
use rfd::FileDialog;
use std::path::Path;

fn starter(id: &str, title: &str, command: Command) -> Tool {
    Tool { schema: "craft.tool.1".into(), id: format!("studio.example.{id}"), version: [1, 0, 0], title: title.into(), command }
}

fn voice() -> Result<Tool, String> {
    Tool::read(include_bytes!("../../../examples/tools/VoiceLift.json"))
}

fn starters() -> [Tool; 4] {
    [
        starter("matte", "Matte", Command::Matte(Default::default())),
        starter("rig", "Rig", Command::Rig(Default::default())),
        starter("wipe", "Wipe", Command::Wipe(Wipe { softness: 0.12, slant: 0.25, reverse: false })),
        starter("markers", "Markers", Command::Markers(OnsetControls { threshold: 0.35, spacing_ms: 250 })),
    ]
}

fn inspect(tool: &Tool) -> Result<Descriptor, String> {
    tool.validate()?;
    let mut review = Review::default();
    review.import(&tool.pack()?)?;
    review.descriptor()
}

enum Change {
    Back,
    Load(Box<Tool>),
}

struct Source {
    original: String,
    text: String,
}

pub(super) struct Designer {
    tool: Tool,
    baseline: Tool,
    source: Option<Source>,
    pending: Option<Change>,
    notice: Option<Result<String, String>>,
}

impl Designer {
    pub(super) fn new() -> Self {
        match voice() {
            Ok(tool) => Self::from_tool(tool),
            Err(error) => {
                let [matte, ..] = starters();
                let mut designer = Self::from_tool(matte);
                designer.notice = Some(Err(format!("Cannot load Voice Lift. {error}")));
                designer
            }
        }
    }

    fn from_tool(tool: Tool) -> Self {
        Self { baseline: tool.clone(), tool, source: None, pending: None, notice: None }
    }

    pub(super) fn dirty(&self) -> bool {
        self.tool != self.baseline || self.source.as_ref().is_some_and(|s| s.text != s.original)
    }

    fn change(&mut self, action: Change) -> bool {
        match action {
            Change::Back => true,
            Change::Load(tool) => {
                *self = Self::from_tool(*tool);
                false
            }
        }
    }

    fn edit_json(&mut self) -> Result<(), String> {
        let text = serde_json::to_string_pretty(&self.tool).map_err(|e| e.to_string())?;
        self.source = Some(Source { original: text.clone(), text });
        Ok(())
    }

    fn use_json(&mut self) -> Result<(), String> {
        let source = self.source.as_ref().ok_or("Open the JSON editor first.")?;
        let next = Tool::read(source.text.as_bytes())?;
        if std::mem::discriminant(&next.command) != std::mem::discriminant(&self.tool.command) {
            return Err("Start or open another tool to change the operation.".into());
        }
        inspect(&next)?;
        self.tool = next;
        self.source = None;
        Ok(())
    }

    fn save(&mut self, folder: &Path) -> Result<String, String> {
        if self.source.is_some() {
            return Err("Use or discard the JSON edits before saving.".into());
        }
        inspect(&self.tool)?;
        let receipt = craft_ext::tool::save(folder, &self.tool)?;
        self.baseline = self.tool.clone();
        Ok(receipt)
    }

    fn load(&mut self, result: Result<Tool, String>) -> Option<Change> {
        match result {
            Ok(tool) => Some(Change::Load(Box::new(tool))),
            Err(error) => {
                self.notice = Some(Err(format!("Cannot open tool. {error}")));
                None
            }
        }
    }

    fn toolbar(&mut self, ui: &mut Ui) -> Option<Change> {
        if ui.button("Back to recipe").clicked() {
            return Some(Change::Back);
        }
        if ui.button("Open tool JSON…").clicked() {
            let path = FileDialog::new().add_filter("Tool source", &["json"]).pick_file()?;
            return self.load(craft_ext::bounded(&path, MAX_PACKAGE_BYTES).map_err(|e| e.to_string()).and_then(|bytes| Tool::read(&bytes)));
        }
        ui.label("New");
        if ui.button("Voice Lift").clicked() {
            return self.load(voice());
        }
        for tool in starters() {
            if ui.button(tool.title.as_str()).clicked() {
                return Some(Change::Load(Box::new(tool)));
            }
        }
        None
    }

    pub(super) fn show(&mut self, ui: &mut Ui) -> bool {
        ui.heading("Tool designer");
        if self.pending.is_some() {
            ui.label("Discard unsaved tool edits?");
            if ui.button("Keep editing").clicked() {
                self.pending = None;
            } else if ui.button("Discard tool edits").clicked()
                && let Some(change) = self.pending.take()
            {
                return self.change(change);
            }
            return false;
        }
        if let Some(change) = ui.horizontal_wrapped(|ui| self.toolbar(ui)).inner {
            ui.ctx().request_repaint();
            if self.dirty() {
                self.pending = Some(change);
                return false;
            }
            return self.change(change);
        }
        ui.separator();
        if self.dirty() {
            ui.strong("Unsaved tool");
        }
        if let Some(source) = &mut self.source {
            let label = ui.label("Tool JSON · keep the same operation").id;
            if ui
                .add(
                    egui::TextEdit::multiline(&mut source.text)
                        .font(egui::TextStyle::Monospace)
                        .desired_rows(15)
                        .desired_width(ui.available_width())
                        .char_limit(MAX_PACKAGE_BYTES),
                )
                .labelled_by(label)
                .changed()
            {
                self.notice = None;
            }
            if ui.button("Use JSON").clicked() {
                self.notice = self.use_json().err().map(Err);
            } else if ui.button("Discard JSON edits").clicked() {
                self.source = None;
                self.notice = None;
            }
        } else {
            let previous = self.tool.clone();
            fields(ui, &mut self.tool);
            if previous != self.tool {
                self.notice = None;
            }
            if ui.button("Advanced JSON").clicked() {
                self.notice = self.edit_json().err().map(Err);
                return false;
            }
            ui.separator();
            match inspect(&self.tool) {
                Ok(info) => {
                    ui.strong(info.operation);
                    ui.label(info.detail);
                    for target in info.targets {
                        ui.label(format!("{:?} · {} · {}", target.host, target.menu, target.selection));
                        if let Some(reason) = target.refusal {
                            ui.label(format!("Unavailable · {reason}"));
                        }
                    }
                    ui.label(format!("Permission · {}", info.permission));
                    ui.small("Saving grants no access. Review the selection in the editor.");
                    if ui.button("Save JSON and .craftplugin…").clicked()
                        && let Some(folder) = FileDialog::new().pick_folder()
                    {
                        self.notice = Some(self.save(&folder));
                    }
                }
                Err(error) => {
                    ui.colored_label(ui.visuals().error_fg_color, format!("Check the tool before saving. {error}"));
                }
            }
        }
        match &self.notice {
            Some(Ok(receipt)) => {
                ui.label(receipt.as_str());
            }
            Some(Err(error)) => {
                ui.colored_label(ui.visuals().error_fg_color, error.as_str());
            }
            None => {}
        }
        false
    }
}

fn fields(ui: &mut Ui, tool: &mut Tool) {
    for (label, value) in [("Title", &mut tool.title), ("Package ID", &mut tool.id)] {
        let id = ui.label(label).id;
        ui.add(egui::TextEdit::singleline(value).desired_width(ui.available_width()).char_limit(MAX_PACKAGE_BYTES)).labelled_by(id);
    }
    ui.small("Use your own package ID. Increase the version for revisions.");
    ui.horizontal_wrapped(|ui| {
        for (label, part) in ["Major", "Minor", "Patch"].into_iter().zip(&mut tool.version) {
            let id = ui.label(label).id;
            ui.add(egui::DragValue::new(part)).labelled_by(id);
        }
    });
    ui.separator();
    ui.strong(format!("{} defaults", tool.command.name()));
    match &mut tool.command {
        Command::Audio(chain) => {
            for (index, stage) in chain.stages.iter_mut().enumerate() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!("{}.", index + 1));
                    match stage {
                        Stage::Gain { db } => {
                            ui.add(egui::Slider::new(db, -96.0..=24.0).text("Gain (dB)"));
                        }
                        Stage::Clip { ceiling_db } => {
                            ui.add(egui::Slider::new(ceiling_db, -60.0..=0.0).text("Ceiling (dB)"));
                        }
                        Stage::HighPass { hz } => {
                            let id = ui.label("High pass (Hz)").id;
                            ui.add(egui::DragValue::new(hz)).labelled_by(id);
                        }
                        Stage::LowPass { hz } => {
                            let id = ui.label("Low pass (Hz)").id;
                            ui.add(egui::DragValue::new(hz)).labelled_by(id);
                        }
                        Stage::Compressor { threshold_db, ratio, attack_ms, release_ms } => {
                            ui.add(egui::Slider::new(threshold_db, -80.0..=0.0).text("Threshold (dB)"));
                            ui.add(egui::Slider::new(ratio, 1.0..=40.0).text("Ratio"));
                            ui.add(egui::Slider::new(attack_ms, 0.1..=500.0).text("Attack (ms)"));
                            ui.add(egui::Slider::new(release_ms, 1.0..=5000.0).text("Release (ms)"));
                        }
                        Stage::Echo { delay_ms, feedback, mix } => {
                            ui.add(egui::Slider::new(delay_ms, 1.0..=2000.0).text("Delay (ms)"));
                            ui.add(egui::Slider::new(feedback, -0.95..=0.95).text("Feedback"));
                            ui.add(egui::Slider::new(mix, 0.0..=1.0).text("Mix"));
                        }
                    }
                });
            }
        }
        Command::Matte(matte) => {
            ui.checkbox(&mut matte.invert, "Invert matte");
            ui.checkbox(&mut matte.limit_to_selection, "Limit to current selection");
            let mut limited = matte.range.is_some();
            if ui.checkbox(&mut limited, "Use a tonal range").changed() {
                matte.range = limited.then_some([0.25, 0.75]);
                matte.falloff = 0.0;
            }
            if let Some([low, high]) = &mut matte.range {
                ui.add(egui::Slider::new(low, 0.0..=1.0).text("Lower bound"));
                ui.add(egui::Slider::new(high, 0.0..=1.0).text("Upper bound"));
                ui.add(egui::Slider::new(&mut matte.falloff, 0.0..=1.0).text("Falloff"));
            }
        }
        Command::Rig(rig) => {
            ui.horizontal_wrapped(|ui| {
                ui.radio_value(&mut rig.bend, Bend::Pole, "Follow pole");
                ui.radio_value(&mut rig.bend, Bend::Clockwise, "Clockwise");
                ui.radio_value(&mut rig.bend, Bend::Counterclockwise, "Counterclockwise");
            });
            for (label, value) in ["Target X offset (px)", "Target Y offset (px)"].into_iter().zip(&mut rig.target_offset) {
                let id = ui.label(label).id;
                ui.add(egui::DragValue::new(value).speed(0.1)).labelled_by(id);
            }
            if rig.bend == Bend::Pole {
                let id = ui.label("Pole deadband (px)").id;
                ui.add(egui::DragValue::new(&mut rig.pole_deadband).speed(0.1)).labelled_by(id);
            }
        }
        Command::Wipe(wipe) => {
            ui.add(egui::Slider::new(&mut wipe.softness, 0.000001..=1.0).text("Edge softness"));
            ui.add(egui::Slider::new(&mut wipe.slant, -1.0..=1.0).text("Slant"));
            ui.checkbox(&mut wipe.reverse, "Reverse direction");
        }
        Command::Markers(markers) => {
            ui.add(egui::Slider::new(&mut markers.threshold, 0.001..=1.0).text("Attack threshold"));
            ui.add(egui::Slider::new(&mut markers.spacing_ms, 20..=2000).text("Minimum spacing (ms)"));
        }
        _ => {
            ui.label("Use Advanced JSON for this tool’s defaults.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn starters_survive_json_and_have_review_targets() {
        for tool in starters().into_iter().chain([voice().unwrap()]) {
            let mut designer = Designer::from_tool(tool.clone());
            designer.edit_json().unwrap();
            assert!(!designer.dirty());
            designer.use_json().unwrap();
            assert_eq!(designer.tool, tool);
            let info = inspect(&designer.tool).unwrap();
            assert!(!info.targets.is_empty());
            assert!(!info.permission.is_empty());
        }
    }

    #[test]
    fn invalid_or_swapped_json_stays_dirty_and_preserves_controls() {
        let [matte, rig, _, _] = starters();
        let mut designer = Designer::from_tool(matte.clone());
        designer.edit_json().unwrap();
        let mut invalid = matte.clone();
        invalid.id.clear();
        for text in ["{".to_string(), serde_json::to_string(&invalid).unwrap(), serde_json::to_string(&rig).unwrap()] {
            designer.source.as_mut().unwrap().text = text.clone();
            assert!(designer.use_json().is_err());
            assert!(designer.dirty());
            assert_eq!(designer.source.as_ref().unwrap().text, text);
            assert_eq!(designer.tool, matte);
        }
        let mut edited = matte;
        edited.title = "Highlight Mask".into();
        designer.source.as_mut().unwrap().text = serde_json::to_string(&edited).unwrap();
        designer.use_json().unwrap();
        assert!(designer.dirty());
        assert_eq!(designer.tool, edited);
    }

    #[test]
    fn only_successful_pair_save_clears_dirty_state() {
        let mut designer = Designer::from_tool(voice().unwrap());
        let folder = std::env::temp_dir().join(format!(
            "studio-tool-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        fs::create_dir(&folder).unwrap();
        designer.tool.title = "Speech".into();
        assert!(designer.dirty());
        designer.save(&folder).unwrap();
        assert!(!designer.dirty());
        let json = folder.join(format!("{}.json", designer.tool.id));
        let package = folder.join(format!("{}.craftplugin", designer.tool.id));
        designer.tool.title.push_str(" revised");
        assert!(designer.save(&folder).is_err());
        assert!(designer.dirty());
        assert_eq!(Tool::read(&fs::read(&json).unwrap()).unwrap(), designer.baseline);
        assert_eq!(fs::read(&package).unwrap(), designer.baseline.pack().unwrap());
        fs::remove_file(json).unwrap();
        fs::remove_file(package).unwrap();
        fs::remove_dir(folder).unwrap();
    }
}
