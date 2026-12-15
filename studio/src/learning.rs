use craft_plugin_review::{ColorModel, Draft, Swatches, reference::Reference};
use eframe::egui::{self, Ui};
use rfd::FileDialog;

pub struct Learner {
    samples: Swatches,
    model: Result<ColorModel, String>,
    probe: [u8; 3],
    target: Reference,
    id: String,
    message: Option<String>,
}

pub enum Action {
    Stay,
    Back,
    Use(Draft),
}

fn palette(ui: &mut Ui, title: &str, group: &mut Vec<[u8; 3]>, probe: [u8; 3]) -> bool {
    let mut changed = false;
    let mut remove = None;
    ui.strong(format!("{title} · {} / {}", group.len(), Swatches::MAX_PER_CLASS));
    ui.horizontal_wrapped(|ui| {
        for (i, rgb) in group.iter_mut().enumerate() {
            ui.push_id((title, i), |ui| {
                ui.horizontal(|ui| {
                    changed |= ui.color_edit_button_srgb(rgb).changed();
                    if ui.small_button("−").on_hover_text(format!("Remove {title} color {}", i + 1)).clicked() {
                        remove = Some(i);
                    }
                });
            });
        }
    });
    if let Some(index) = remove {
        group.remove(index);
        changed = true;
    }
    if ui.add_enabled(group.len() < Swatches::MAX_PER_CLASS, egui::Button::new(format!("Add probe to {title}"))).clicked() {
        group.push(probe);
        changed = true;
    }
    changed
}

impl Learner {
    pub fn new() -> Result<Self, String> {
        let samples = Swatches::read(include_bytes!("../../examples/learning/Marigold.json"))?;
        let model = samples.fit(|| true);
        Ok(Self { samples, model, probe: [255, 149, 52], target: Reference::Grade, id: "studio.example.my-key".into(), message: None })
    }

    fn load(&mut self) -> Result<(), String> {
        let Some(path) = FileDialog::new().add_filter("RGB swatches", &["json"]).pick_file() else {
            return Ok(());
        };
        let bytes = craft_ext::bounded(&path, Swatches::MAX_BYTES).map_err(|e| e.to_string())?;
        let samples = Swatches::read(&bytes)?;
        let model = samples.fit(|| true)?;
        self.samples = samples;
        self.model = Ok(model);
        Ok(())
    }

    fn save(&self) -> Result<(), String> {
        self.model.as_ref().map_err(Clone::clone)?;
        let Some(path) = FileDialog::new().set_file_name("colors.json").save_file() else {
            return Ok(());
        };
        let bytes = serde_json::to_vec(&self.samples).map_err(|e| e.to_string())?;
        craft_ext::publish(&path, &bytes, false).map_err(|e| e.to_string())
    }

    pub fn show(&mut self, ui: &mut Ui) -> Action {
        if ui.button("Back to draft").clicked() {
            return Action::Back;
        }
        ui.heading("Learn a color key");
        ui.label("Train on two groups of RGB colors. The draft includes the fitted centers. Save the swatches separately to train again.");
        ui.horizontal_wrapped(|ui| {
            if ui.button("Load swatches…").clicked() {
                self.message = self.load().err();
            }
            if ui.button("Save swatches…").clicked() {
                self.message = self.save().err();
            }
            ui.color_edit_button_srgb(&mut self.probe);
            ui.label(format!("Probe RGB {:?}", self.probe));
            if let Ok(model) = &self.model {
                let score = model.margin(self.probe);
                let group = if score > 0.0 {
                    "Included"
                } else if score < 0.0 {
                    "Excluded"
                } else {
                    "On boundary"
                };
                ui.label(format!("{group} · margin {score:+.3}"));
            }
        });
        let mut changed = ui.add(egui::Slider::new(&mut self.samples.clusters, 1..=4).text("Centers per group")).changed();
        ui.separator();
        changed |= palette(ui, "Include", &mut self.samples.include, self.probe);
        ui.separator();
        changed |= palette(ui, "Exclude", &mut self.samples.exclude, self.probe);
        if changed {
            self.model = self.samples.fit(|| true);
            self.message = None;
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.target, Reference::Grade, "Grade · all three editors");
            ui.selectable_value(&mut self.target, Reference::Portrait, "Portrait · selected pixels");
            ui.label("Package ID");
            ui.text_edit_singleline(&mut self.id);
        });
        match &self.model {
            Err(e) => {
                ui.colored_label(ui.visuals().error_fg_color, e.as_str());
            }
            Ok(model) => {
                if ui.button("Create editable draft").clicked() {
                    match model.draft(&self.id, self.target) {
                        Ok(draft) => return Action::Use(draft),
                        Err(e) => self.message = Some(e),
                    }
                }
            }
        }
        if let Some(message) = &self.message {
            ui.colored_label(ui.visuals().error_fg_color, message);
        }
        Action::Stay
    }
}
