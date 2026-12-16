use super::{Artifact, Draft, Editor, Preview, Reference, Ui, View, egui, widgets};
use crate::{media::SampleMedia, presentation};
use std::time::{Duration, Instant};

const EXAMPLES: [(&str, &str); 4] = [
    ("Tint shadows", include_str!("../../../examples/live/Indigo.live")),
    ("Move a light", include_str!("../../../examples/live/Ripples.live")),
    ("Arrange a coil", include_str!("../../../examples/live/Coil.live")),
    ("Smooth flashes", include_str!("../../../examples/live/Stabilize.live")),
];

type Inputs = (Reference, bool, bool);

#[derive(Default)]
pub(super) struct Session {
    text: Option<String>,
    due: Option<Instant>,
    result: Option<Result<Box<Trial>, String>>,
    retained: Option<(Inputs, SampleMedia)>,
    detached: bool,
    layout: presentation::Layout,
    discard: bool,
}

pub(super) enum Action {
    Stay,
    Back,
    Cancel,
    Apply(Box<Draft>),
}

struct Trial {
    original: Draft,
    source: Vec<u8>,
    baseline: Vec<f32>,
    draft: Draft,
    artifact: Artifact,
    preview: Preview,
    media: SampleMedia,
    view: View,
    error: Option<String>,
}

impl Trial {
    fn compile(text: &str) -> Result<Box<Self>, String> {
        let draft = Draft::from_live("studio.example.formula", text.as_bytes())?;
        let artifact = Artifact::prepare(&draft)?;
        Ok(Box::new(Self {
            original: draft.clone(),
            source: artifact.source.clone(),
            baseline: artifact.controls.iter().map(|c| c.default).collect(),
            draft,
            artifact,
            preview: Preview::new(),
            media: Default::default(),
            view: View::default(),
            error: None,
        }))
    }

    fn inputs(&self) -> Inputs {
        (self.draft.settings.operation(), self.artifact.reference, self.artifact.second_reference)
    }

    fn replace(&mut self, ctx: &egui::Context, candidate: Result<Draft, String>) {
        match candidate.and_then(|d| Ok((Artifact::prepare(&d)?, d))) {
            Ok((artifact, draft)) => {
                self.artifact = artifact;
                self.draft = draft;
                self.error = None;
                self.preview.queue(ctx, true);
                ctx.request_repaint_of(egui::ViewportId::ROOT);
            }
            Err(error) => self.error = Some(error),
        }
    }

    fn controls(&mut self, ui: &mut Ui) {
        if self.artifact.controls.is_empty() && self.artifact.colors.is_empty() {
            ui.label("This formula has no adjustable parameters. Try a different example or use a parameter in the result.");
            return;
        }
        ui.strong("Try the controls");
        ui.label("Editing the text resets the controls. Choose Use trial values to keep changes in the blocks.");
        if ui.button("Reset trial").clicked() {
            self.replace(ui.ctx(), Ok(self.original.clone()));
        }
        for (i, color) in self.artifact.colors.iter().enumerate() {
            let mut rgb = color.default;
            if ui
                .horizontal(|ui| {
                    let label = ui.label(color.label.as_str());
                    craft_plugin_review::ColorControl::edit(&mut rgb, |v| ui.color_edit_button_srgb(v).labelled_by(label.id).changed())
                })
                .inner
            {
                let mut next = self.draft.clone();
                self.replace(ui.ctx(), next.set_color(i, rgb).map(|_| next));
                return;
            }
        }
        match presentation::edit_defaults(ui, &self.draft, &self.artifact.controls, Some(&self.baseline)) {
            Ok(None) => {}
            Ok(Some(next)) => self.replace(ui.ctx(), Ok(next)),
            Err(e) => self.error = Some(e),
        }
        if let Some(e) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, e.as_str());
        }
    }

    fn sample(&mut self, ui: &mut Ui) {
        let op = self.draft.settings.operation();
        ui.heading(format!("Formula sample · {}", op.name()));
        let loaded = self.media.poll();
        if self.media.show(ui, op, self.artifact.reference, self.artifact.second_reference) || loaded {
            self.view.held = 1;
            self.preview.queue(ui.ctx(), true);
        }
        if widgets::sample_settings(ui, &mut self.view, op, &self.artifact.brushes, self.artifact.inputs.is_some_and(|info| info.reads_time)) {
            self.preview.queue(ui.ctx(), true);
        }
        self.preview.update(ui.ctx(), &self.draft, self.view, self.media.current.as_ref());
        let controls = if op == Reference::Portrait { self.artifact.controls.as_slice() } else { &[] };
        if let Some((point, xy)) = self.preview.canvas(ui, &mut self.view, controls) {
            let mut next = self.draft.clone();
            self.replace(ui.ctx(), next.set_point(&point, xy).map(|_| next));
        }
    }
}

impl Session {
    fn invalidate(&mut self, text: &str) {
        if self.text.as_deref() != Some(text) {
            self.text = Some(text.to_owned());
            if let Some(Ok(trial)) = self.result.take() {
                self.retained = Some((trial.inputs(), trial.media));
            }
            self.due = Some(Instant::now() + Duration::from_millis(180));
            self.discard = false;
        }
    }

    fn check(&mut self, ctx: &egui::Context, text: &str, now: bool) {
        self.invalidate(text);
        if let Some(due) = self.due {
            let wait = due.saturating_duration_since(Instant::now());
            if !now && !wait.is_zero() {
                ctx.request_repaint_after(wait);
                return;
            }
            self.due = None;
            let mut result = Trial::compile(text);
            if let Ok(trial) = &mut result
                && let Some((inputs, media)) = self.retained.take()
                && trial.inputs() == inputs
            {
                trial.media = media;
            }
            self.result = Some(result);
        }
    }

    pub(super) fn take_sample(&mut self) -> (SampleMedia, View) {
        match self.result.take() {
            Some(Ok(trial)) => (trial.media, trial.view),
            _ => Default::default(),
        }
    }

    pub(super) fn edit(&mut self, ui: &mut Ui, editor: &mut Editor, can_apply: bool) -> Action {
        ui.heading("Live formula");
        ui.label("Pick an example and move its controls. Your draft stays unchanged until you choose Use formula or Use trial values.");
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(!editor.formula_dirty, |ui| {
                ui.menu_button("Examples", |ui| {
                    for (name, source) in EXAMPLES {
                        if ui.button(name).clicked() {
                            editor.text = source.into();
                            editor.error = None;
                            ui.close();
                        }
                    }
                });
                if ui.button("Open formula…").clicked() {
                    editor.error = editor.open_formula().err();
                }
            });
            if ui.button("Save formula as…").clicked() {
                editor.error = editor.save_formula().err();
            }
        });
        if editor.formula_dirty {
            ui.label("Unsaved text. Save a .live file to keep comments and loops or switch examples.");
        }
        if let Some(error) = &editor.error {
            ui.colored_label(ui.visuals().error_fg_color, error.as_str());
        }
        let label = ui.label("Formula text");
        egui::ScrollArea::vertical().id_salt("formula text").max_height(300.).show(ui, |ui| {
            if ui
                .add(
                    egui::TextEdit::multiline(&mut editor.text)
                        .char_limit(65536)
                        .font(egui::TextStyle::Monospace)
                        .desired_rows(10)
                        .desired_width(f32::INFINITY),
                )
                .labelled_by(label.id)
                .changed()
            {
                editor.formula_dirty = true;
                editor.error = None;
            }
        });
        let now = ui.button("Check").on_hover_text("Check now without waiting for a pause in typing").clicked();
        self.check(ui.ctx(), &editor.text, now || self.text.is_none());
        let mut action = Action::Stay;
        match &self.result {
            None => {
                ui.label("Checking formula…");
            }
            Some(Err(e)) => {
                ui.colored_label(ui.visuals().error_fg_color, e.as_str());
                if let Some(line) = error_line(&editor.text, e) {
                    ui.monospace(line);
                }
            }
            Some(Ok(trial)) => {
                let compatible = trial.artifact.destinations.iter().filter(|d| d.compatible.is_ok()).map(|d| d.editor).collect::<Vec<_>>();
                if compatible.is_empty() {
                    ui.label("No compatible editor. Review the requirements below.");
                } else {
                    ui.label(format!("Ready for {}", compatible.join(", ")));
                }
                ui.collapsing("Where can I use it?", |ui| {
                    for d in &trial.artifact.destinations {
                        match &d.compatible {
                            Ok(()) => {
                                ui.label(format!("{} · {} · {}", d.editor, d.menu, d.selection));
                            }
                            Err(e) => {
                                ui.label(format!("{} · {e}", d.editor));
                            }
                        }
                    }
                });
                if !can_apply {
                    ui.label("Choose Back to draft and fix the recipe error before applying. This keeps Undo available.");
                } else {
                    ui.label("Applying replaces the draft, including later layout edits. Undo returns to the previous recipe.");
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Use formula").on_hover_text("Use the defaults in the text").clicked() {
                            action = Action::Apply(Box::new(trial.original.clone()));
                        }
                        if trial.artifact.source != trial.source && ui.button("Use trial values").clicked() {
                            action = Action::Apply(Box::new(trial.draft.clone()));
                        }
                    });
                }
            }
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("Back to draft").on_hover_text("Keep the text in this session and drop trial values").clicked() {
                action = Action::Back;
            }
            if ui.button("Cancel edits").clicked() {
                if editor.formula_dirty {
                    self.discard = true;
                } else {
                    action = Action::Cancel;
                }
            }
        });
        if self.discard {
            ui.label("Discard unsaved formula text?");
            if ui.button("Keep editing").clicked() {
                self.discard = false;
            }
            if ui.button("Discard formula").clicked() {
                action = Action::Cancel;
            }
        }
        action
    }

    pub(super) fn show(&mut self, ui: &mut Ui, text: &str) {
        self.check(ui.ctx(), text, self.text.is_none());
        let id = egui::ViewportId::from_hash_of("studio-live-trial");
        presentation::window_buttons(ui, id, &mut self.detached);
        let Some(Ok(trial)) = &mut self.result else {
            ui.label("The sample will appear when the formula passes its check.");
            if self.detached {
                presentation::window(ui, id, "Formula preview", &mut self.detached, |ui| {
                    ui.label("Check the formula in Studio to continue.");
                });
            }
            return;
        };
        if self.detached {
            presentation::window(ui, id, "Formula preview", &mut self.detached, |ui| {
                self.layout.choose(ui);
                self.layout.show(ui, |ui, region| match region {
                    presentation::Region::Controls => trial.controls(ui),
                    presentation::Region::Sample => trial.preview.show(ui, &mut trial.view),
                });
            });
        } else {
            trial.controls(ui);
        }
        trial.sample(ui);
        ui.collapsing("How this effect works", |ui| widgets::guide(ui, trial.draft.settings.operation()));
    }
}

fn error_line<'a>(text: &'a str, error: &str) -> Option<&'a str> {
    let number = error.strip_prefix("Line ")?.split_once('.')?.0.parse::<usize>().ok()?;
    text.lines().nth(number.checked_sub(1)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::{self, Output};
    use std::sync::atomic::AtomicBool;

    fn picture(draft: &Draft) -> Vec<u8> {
        let sample = sample::render(draft.recipe().unwrap(), View::default(), None, &AtomicBool::new(false)).unwrap();
        let Output::Picture { after, .. } = sample else { panic!("Expected a picture") };
        after
    }

    #[test]
    fn formula_trial_changes_the_render_and_resets_without_rewriting_the_source() {
        let ctx = egui::Context::default();
        let mut trial = Trial::compile(EXAMPLES[0].1).unwrap();
        let original = picture(&trial.original);
        let mut next = trial.draft.clone();
        next.set_default(0, 0.).unwrap();
        trial.replace(&ctx, Ok(next));
        assert_ne!(trial.artifact.source, trial.source);
        assert_ne!(picture(&trial.draft), original);
        let edited = trial.artifact.source.clone();
        trial.replace(&ctx, Err("Invalid trial".into()));
        assert_eq!(trial.artifact.source, edited);
        trial.replace(&ctx, Ok(trial.original.clone()));
        assert_eq!(trial.artifact.source, trial.source);
        assert_eq!(picture(&trial.draft), original);
    }

    #[test]
    fn invalid_edits_drop_stale_trials_and_show_the_faulty_line() {
        let ctx = egui::Context::default();
        let mut session = Session::default();
        session.check(&ctx, EXAMPLES[1].1, true);
        assert!(matches!(session.result, Some(Ok(_))));
        let bad = "craft.live.1 Grade\n# try another expression\n\nreturn missing()";
        session.invalidate(bad);
        assert!(session.result.is_none());
        session.check(&ctx, bad, true);
        let Some(Err(e)) = &session.result else { panic!("Expected a diagnostic") };
        assert_eq!(error_line(bad, e), Some("return missing()"));
        for (_, source) in EXAMPLES {
            session.check(&ctx, source, true);
            let trial = session.result.as_ref().unwrap().as_ref().unwrap();
            assert!(trial.artifact.destinations.iter().any(|d| d.compatible.is_ok()));
        }
    }

    #[test]
    fn checking_unchanged_text_keeps_direct_manipulation_and_color_values() {
        let ctx = egui::Context::default();
        let mut session = Session::default();
        let source = EXAMPLES[1].1;
        session.check(&ctx, source, true);
        let trial = session.result.as_mut().unwrap().as_mut().unwrap();
        let point = craft_plugin_review::Control::points(&trial.artifact.controls).remove(0);
        let mut moved = trial.draft.clone();
        moved.set_point(&point, [0.25, 0.75]).unwrap();
        trial.replace(&ctx, Ok(moved));
        session.check(&ctx, source, true);
        let trial = session.result.as_ref().unwrap().as_ref().unwrap();
        assert_ne!(trial.artifact.controls[point.x].default, trial.baseline[point.x]);
        assert_ne!(trial.artifact.controls[point.y].default, trial.baseline[point.y]);
        session.check(&ctx, EXAMPLES[0].1, true);
        let trial = session.result.as_mut().unwrap().as_mut().unwrap();
        let mut next = trial.draft.clone();
        let rgb = [0.25, 0.5, 0.75];
        next.set_color(0, rgb).unwrap();
        trial.replace(&ctx, Ok(next));
        assert_eq!(trial.artifact.colors[0].default, rgb);
        assert_eq!(trial.artifact.controls[0].default, trial.baseline[0]);
    }
}
