use crate::{
    media::Media,
    sample::{self, View},
    widgets::Display,
};
use craft_plugin_review::{Draft, PreviewTask};
use eframe::egui::{self, Ui};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

pub struct Preview {
    due: Option<Instant>,
    job: Option<PreviewTask<sample::Output>>,
    sample: Option<Result<Display, String>>,
    split: f32,
}

impl Preview {
    pub fn new() -> Self {
        Self { due: Some(Instant::now()), job: None, sample: None, split: 0.42 }
    }

    pub fn queue(&mut self, ctx: &egui::Context, valid: bool) {
        self.job = None;
        self.sample = None;
        let delay = Duration::from_millis(110);
        self.due = valid.then(|| Instant::now() + delay);
        if valid {
            ctx.request_repaint_after(delay);
        }
    }

    pub fn update(&mut self, ctx: &egui::Context, draft: &Draft, view: View, media: Option<&Arc<Media>>) {
        if let Some(done) = self.job.as_ref().and_then(PreviewTask::poll) {
            self.job = None;
            self.sample = Some(done.map(|output| Display::load(ctx, output)));
        }
        let Some(due) = self.due else { return };
        let wait = due.saturating_duration_since(Instant::now());
        if !wait.is_zero() {
            ctx.request_repaint_after(wait);
            return;
        }
        self.due = None;
        let media = media.cloned();
        let wake = ctx.clone();
        match draft.recipe().and_then(|recipe| {
            PreviewTask::start_interruptible(move |stop| sample::render(recipe, view, media.as_deref(), &stop), move || wake.request_repaint())
        }) {
            Ok(task) => self.job = Some(task),
            Err(e) => self.sample = Some(Err(e)),
        }
    }

    pub fn show(&mut self, ui: &mut Ui, view: &mut View) {
        match &self.sample {
            None => {
                ui.spinner();
            }
            Some(Ok(display)) => display.show(ui, &mut self.split, &mut view.held),
            Some(Err(e)) => {
                ui.colored_label(ui.visuals().error_fg_color, e.as_str());
                if ui.button("Retry preview").clicked() {
                    self.queue(ui.ctx(), true);
                }
            }
        }
    }
}
