use craft_ext::bake::{Source, Stages, Target};
use craft_plugin_review::{Draft, PreviewTask, reference::Reference};
use eframe::egui::{self, Ui};
use rfd::FileDialog;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub struct Dialog {
    source: Source,
    name: String,
    id: String,
    target: Target,
    task: Option<PreviewTask<Draft>>,
    stop: Arc<AtomicBool>,
    result: Option<Result<Draft, String>>,
}

pub enum Action {
    Stay,
    Back,
    Use(Draft),
}

impl Dialog {
    pub fn choose(operation: Reference) -> Result<Option<Self>, String> {
        let Some(path) = FileDialog::new().add_filter("Numeric source", &["rgb"]).pick_file() else {
            return Ok(None);
        };
        let source = Source::read(&path)?;
        Ok(Some(Self {
            source,
            name: path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            id: "studio.example.my-function".into(),
            target: if operation == Reference::Grade { Target::Grid } else { Target::Curve(operation) },
            task: None,
            stop: Default::default(),
            result: None,
        }))
    }

    pub fn busy(&self) -> bool {
        self.task.is_some()
    }

    pub fn cancel(&self) {
        self.stop.store(true, Ordering::Release);
    }

    fn start(&mut self, ctx: &egui::Context) {
        let source = self.source.clone();
        let id = self.id.clone();
        let target = self.target;
        let ctx = ctx.clone();
        self.stop = Default::default();
        let stop = self.stop.clone();
        self.result = None;
        match PreviewTask::start_interruptible(
            move |interrupt| source.bake(target, &id, || !stop.load(Ordering::Acquire) && !interrupt.load(Ordering::Acquire)),
            move || ctx.request_repaint(),
        ) {
            Ok(job) => self.task = Some(job),
            Err(e) => self.result = Some(Err(e)),
        }
    }

    pub fn show(&mut self, ui: &mut Ui) -> Action {
        ui.heading("Bake numeric source");
        ui.label(format!("{} · {} assignments per sample", self.name, self.source.assignments()));
        ui.label("The worker reads the source shown below and generated numbers only. It requests no document or network access. The OS sandbox is experimental. The result contains ordinary recipe data. Enabling it in an editor is a separate decision.");
        egui::ScrollArea::vertical().max_height(185.0).id_salt("numeric_source").show(ui, |ui| {
            ui.monospace(self.source.text());
        });
        let busy = self.busy();
        ui.add_enabled_ui(!busy, |ui| {
            let before = self.target;
            ui.horizontal_wrapped(|ui| {
                ui.label("Package ID");
                if ui.text_edit_singleline(&mut self.id).changed() {
                    self.result = None;
                }
            });
            ui.selectable_value(&mut self.target, Target::Grid, "Grade · 17³ SDR color table");
            ui.selectable_value(&mut self.target, Target::Kernel, "Optics · 3×3 signed filter");
            ui.horizontal_wrapped(|ui| {
                ui.label("Signed filters");
                for (n, title) in [(Stages::Two, "2 passes"), (Stages::Three, "3 passes"), (Stages::Four, "4 passes")] {
                    ui.selectable_value(&mut self.target, Target::KernelStack(n), title);
                }
            });
            if let Target::KernelStack(_) = self.target {
                ui.label("Each pass samples a 3×3 grid. Use the blue input to choose the stage. Review the ordered filters before saving.");
            }
            if self.target == Target::Kernel {
                ui.label("Nine coordinates supply the weights. Red adds, green subtracts and blue sets the scale. Preview the filter before saving.");
            }
            ui.horizontal_wrapped(|ui| {
                ui.label("17-point curve");
                for &operation in Reference::ALL {
                    ui.selectable_value(&mut self.target, Target::Curve(operation), operation.name());
                }
            });
            if before != self.target {
                self.result = None;
            }
        });
        let count = self.target.count();
        ui.strong(format!("{count} synthetic samples · {} assignments · 5 s limit", count * self.source.assignments()));
        if busy {
            if ui.button("Cancel computation").clicked() {
                self.cancel();
            }
            if self.stop.load(Ordering::Acquire) {
                ui.label("Stopping the worker…");
            } else {
                ui.spinner();
            }
            if let Some(result) = self.task.as_ref().and_then(PreviewTask::poll) {
                self.task = None;
                self.result = Some(if self.stop.load(Ordering::Acquire) { Err("Cancelled. No draft changed.".into()) } else { result });
                ui.ctx().request_repaint();
            }
            return Action::Stay;
        }
        if ui.button("Allow this computation once").clicked() {
            self.start(ui.ctx());
            ui.ctx().request_repaint();
            return Action::Stay;
        }
        if let Some(result) = &self.result {
            match result {
                Ok(draft) => {
                    ui.label(format!("{} · {} · ready for preview", draft.id, draft.settings.operation().name()));
                    if ui.button("Open editable draft").clicked() {
                        return Action::Use(draft.clone());
                    }
                }
                Err(message) => {
                    ui.colored_label(ui.visuals().error_fg_color, message);
                }
            }
        }
        if ui.button("Back to draft").clicked() {
            return Action::Back;
        }
        Action::Stay
    }
}
