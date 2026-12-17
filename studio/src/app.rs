mod cards;
mod fork;
mod library;
mod live;
mod suite;
mod tools;
mod workspace;
use crate::{
    document::{self, Artifact, Editor, TextKind},
    preview::Preview,
    sample::View,
    widgets,
};
use craft_plugin_review::{Draft, Template, reference::Reference};
use eframe::egui::{self, Ui};
use std::collections::VecDeque;
use workspace::Workspace;

enum Replace {
    Switch(Draft, bool),
    Resume(Box<Workspace>),
    CancelPanel,
    Close,
}

pub struct Studio {
    draft: Draft,
    artifact: Result<Artifact, String>,
    selected: Reference,
    controls: bool,
    variation_name: String,
    presentation: Option<crate::presentation::Editor>,
    editor: Option<Editor>,
    live: live::Session,
    last_formula: Option<Editor>,
    blocks: Option<crate::blocks::Workspace>,
    saved_source: Option<Vec<u8>>,
    history: VecDeque<Vec<u8>>,
    redo: Vec<Vec<u8>>,
    gesture: Option<egui::Id>,
    pending: Option<Replace>,
    closing: bool,
    notice: Option<Result<String, String>>,
    preview: Preview,
    learner: Option<crate::learning::Learner>,
    baker: Option<crate::bake::Dialog>,
    cards: Option<cards::Designer>,
    suite: Option<suite::Designer>,
    tools: Option<tools::Designer>,
    library: library::Browser,
    fork: Option<fork::Fork>,
    gallery: Option<crate::gallery::Gallery>,
    view: View,
    media: crate::media::SampleMedia,
    bounds: [u32; 2],
}

impl Studio {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Result<Self, String> {
        let mut args = std::env::args_os().skip(1);
        let mode = args.next();
        let panel = mode.as_deref() == Some(std::ffi::OsStr::new("--panel"));
        let mut bounds = [1920, 1080];
        let mut presentation = None;
        let (draft, saved) = if panel || mode.as_deref() == Some(std::ffi::OsStr::new("--open")) {
            let path = args.next().ok_or("Supply a local recipe, formula, mesh, palette, look or package after --open or --panel.")?;
            if args.next().is_some() {
                return Err("Open one file at a time.".into());
            }
            let path = std::path::Path::new(&path);
            if !panel && path.extension().is_some_and(|s| s.eq_ignore_ascii_case("craftstudio")) {
                let workspace = Workspace::read(path)?;
                bounds = workspace.bounds;
                presentation = workspace.panel;
                (workspace.draft, true)
            } else {
                document::read(path)?
            }
        } else {
            (document::starter(Reference::Grade, true)?, true)
        };
        let selected = draft.settings.operation();
        let artifact = Artifact::prepare(&draft)?;
        if panel {
            presentation = Some(crate::presentation::Editor::for_preview(&draft, &artifact)?);
        }
        Ok(Self {
            saved_source: saved.then(|| artifact.source.clone()),
            artifact: Ok(artifact),
            draft,
            selected,
            controls: true,
            variation_name: String::new(),
            presentation,
            editor: None,
            live: Default::default(),
            last_formula: None,
            blocks: None,
            redo: Vec::new(),
            gesture: None,
            history: VecDeque::new(),
            pending: None,
            closing: false,
            notice: None,
            preview: Preview::new(),
            cards: None,
            suite: None,
            tools: None,
            library: Default::default(),
            fork: None,
            gallery: None,
            learner: None,
            baker: None,
            view: View::default(),
            media: Default::default(),
            bounds,
        })
    }

    fn editing(&self) -> bool {
        self.editor.is_some() || self.blocks.is_some() || self.presentation.is_some()
    }

    fn should_confirm_discard(&self) -> bool {
        !self.saved()
            || self.cards.as_ref().is_some_and(cards::Designer::dirty)
            || self.suite.as_ref().is_some_and(suite::Designer::dirty)
            || self.tools.as_ref().is_some_and(tools::Designer::dirty)
            || self.last_formula.as_ref().is_some_and(|e| e.formula_dirty)
            || self.editor.is_some()
            || self.blocks.is_some()
            || self.fork.as_ref().is_some_and(fork::Fork::dirty)
            || self.presentation.as_ref().is_some_and(crate::presentation::Editor::dirty)
    }

    fn saved(&self) -> bool {
        self.artifact.as_ref().is_ok_and(|art| self.saved_source.as_ref() == Some(&art.source))
    }

    fn remember(&mut self, source: Vec<u8>, gesture: Option<egui::Id>) {
        self.redo.clear();
        if gesture.is_some() && self.gesture == gesture {
            return;
        }
        self.gesture = gesture;
        if self.history.len() == 32 {
            self.history.pop_front();
        }
        self.history.push_back(source);
    }

    fn restore(&mut self, ctx: &egui::Context, forward: bool) {
        let next = if forward { self.redo.last() } else { self.history.back() };
        let Some(bytes) = next else { return };
        let Ok(restored) = Draft::read(bytes) else {
            self.notice = Some(Err("Could not restore that draft.".into()));
            return;
        };
        let previous = self.artifact.as_mut().ok().map(|art| std::mem::take(&mut art.source));
        if forward {
            self.redo.pop();
            if let Some(bytes) = previous {
                self.history.push_back(bytes);
            }
        } else {
            self.history.pop_back();
            if let Some(bytes) = previous {
                self.redo.push(bytes);
            }
        }
        self.gesture = None;
        if restored.settings.operation() != self.draft.settings.operation() {
            self.media = Default::default();
        }
        self.selected = restored.settings.operation();
        self.draft = restored;
        self.presentation = Default::default();
        self.view = View::default();
        self.refresh(ctx);
    }

    fn queue(&mut self, ctx: &egui::Context) {
        self.preview.queue(ctx, self.artifact.is_ok());
    }

    fn refresh(&mut self, ctx: &egui::Context) {
        self.artifact = Artifact::prepare(&self.draft);
        if self.view.through.is_some_and(|n| self.artifact.as_ref().map_or(true, |art| n >= art.passes.len())) {
            self.view.through = None;
        }
        self.notice = None;
        self.queue(ctx);
    }

    fn update_sample(&mut self, ctx: &egui::Context) {
        if self.media.poll() {
            self.view.held = 1;
            self.queue(ctx);
        }
        self.preview.update(ctx, &self.draft, self.view, self.media.current.as_ref());
    }

    fn start_fork(&mut self, template: Draft) {
        match fork::Fork::new(template) {
            Ok(fork) => self.fork = Some(fork),
            Err(e) => self.notice = Some(Err(e)),
        }
    }

    fn request(&mut self, ctx: &egui::Context, action: Replace) {
        if self.should_confirm_discard() {
            self.pending = Some(action);
        } else {
            self.replace(ctx, action);
        }
    }

    fn replace(&mut self, ctx: &egui::Context, action: Replace) {
        match action {
            Replace::Switch(draft, saved) => {
                self.selected = draft.settings.operation();
                self.draft = draft;
                self.editor = None;
                self.live = Default::default();
                self.last_formula = None;
                self.blocks = None;
                self.variation_name.clear();
                self.presentation = Default::default();
                self.history.clear();
                self.redo.clear();
                self.gesture = None;
                self.media = Default::default();
                self.view = View::default();
                self.refresh(ctx);
                self.saved_source = self.artifact.as_ref().ok().filter(|_| saved).map(|art| art.source.clone());
            }
            Replace::Resume(workspace) => {
                let Workspace { draft, panel, bounds } = *workspace;
                self.replace(ctx, Replace::Switch(draft, true));
                self.presentation = panel;
                self.bounds = bounds;
            }
            Replace::CancelPanel => {
                if let Some(discarded) = self.presentation.take() {
                    self.draft = discarded.original;
                    self.refresh(ctx);
                }
            }
            Replace::Close => {
                self.closing = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn save(&mut self, source: bool) {
        let Ok(artifact) = &self.artifact else { return };
        match artifact.save(source) {
            Ok(Some(message)) => {
                if source {
                    self.saved_source = Some(artifact.source.clone());
                }
                self.notice = Some(Ok(message));
            }
            Ok(None) => {}
            Err(e) => self.notice = Some(Err(e)),
        }
    }

    fn export_pair(&mut self, ui: &mut Ui) {
        let Ok(artifact) = &self.artifact else { return };
        let mut chosen = None;
        ui.menu_button("Save for editor…", |ui| {
            ui.label("Save editable JSON and a matching package together.");
            for target in &artifact.destinations {
                let button = ui.add_enabled(target.compatible.is_ok(), egui::Button::new(target.editor));
                match &target.compatible {
                    Ok(()) => {
                        if button.on_hover_text(target.selection).clicked() {
                            chosen = Some(target.editor);
                            ui.close();
                        }
                    }
                    Err(reason) => {
                        button.on_disabled_hover_text(reason.as_str());
                    }
                }
            }
        });
        if let Some(editor) = chosen {
            match artifact.save_pair(editor) {
                Ok(Some(message)) => {
                    self.saved_source = Some(artifact.source.clone());
                    self.notice = Some(Ok(message.replace(" → ", " / ")));
                }
                Ok(None) => {}
                Err(e) => self.notice = Some(Err(e)),
            }
        }
    }

    fn drop_file(&mut self, ui: &Ui) {
        let incoming = ui.input(|input| match input.raw.dropped_files.as_slice() {
            [] => None,
            [file] => Some(Some(file.path().to_path_buf())),
            _ => Some(None),
        });
        let Some(incoming) = incoming else { return };
        if self.editing() {
            self.notice = Some(Err("Finish or cancel the current edit before dropping a file.".into()));
            return;
        }
        let Some(path) = incoming else {
            self.notice = Some(Err("Drop one local source, package or workspace at a time.".into()));
            return;
        };
        if path.extension().is_some_and(|s| s.eq_ignore_ascii_case("craftstudio")) {
            match Workspace::read(&path) {
                Ok(workspace) => self.request(ui.ctx(), Replace::Resume(Box::new(workspace))),
                Err(e) => self.notice = Some(Err(e)),
            }
            return;
        }
        match document::read(&path) {
            Ok((draft, saved)) => self.request(ui.ctx(), Replace::Switch(draft, saved)),
            Err(e) => self.notice = Some(Err(e)),
        }
    }

    fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.heading("Plugin Studio");
            ui.separator();
            ui.strong(if self.draft.id.is_empty() { "Untitled" } else { self.draft.id.as_str() });
            ui.label(self.draft.settings.operation().name());
            if !self.saved() {
                ui.label("Unsaved source");
            }
            if self.last_formula.as_ref().is_some_and(|e| e.formula_dirty) {
                ui.label("Unsaved formula · Resume formula to save the text");
            }
            if self.editor.is_some() || self.blocks.is_some() {
                ui.label("Finish or cancel edits before exporting.");
                return;
            }
            ui.menu_button("Workspace", |ui| {
                ui.label("Save the draft, current control values, panel view and selection size.");
                ui.weak("Formula text, local media and undo history stay in this session.");
                ui.weak("Reopening uses these defaults and styles as the new reset point. Export separately.");
                let reviewing = self.presentation.as_ref().is_some_and(crate::presentation::Editor::reviewing);
                if ui
                    .add_enabled(!reviewing, egui::Button::new("Save workspace…"))
                    .on_disabled_hover_text("Finish reviewing the proposed layout first.")
                    .clicked()
                {
                    ui.close();
                    match Workspace::save(self) {
                        Ok(Some(message)) => self.notice = Some(Ok(message)),
                        Ok(None) => {}
                        Err(e) => self.notice = Some(Err(e)),
                    }
                }
                if ui.button("Open workspace…").clicked() {
                    ui.close();
                    match Workspace::open() {
                        Ok(Some(workspace)) => self.request(ui.ctx(), Replace::Resume(Box::new(workspace))),
                        Ok(None) => {}
                        Err(e) => self.notice = Some(Err(e)),
                    }
                }
            });
            if let Some(panel) = &self.presentation {
                let changes = panel.changed_styles();
                ui.label(format!("{} controls · {changes} styles changed · {} values changed", panel.controls.len(), panel.changed_values()));
                ui.weak("Save layout to return to Save for editor…");
                return;
            }
            if self.library.button(ui) {
                return;
            }
            if ui.button("Build suite…").clicked() {
                self.suite = Some(suite::Designer::new());
                return;
            }
            if ui.button("Tool designer…").clicked() {
                self.tools = Some(tools::Designer::new());
                return;
            }
            if ui.button("Card designer…").clicked() {
                self.cards = Some(cards::Designer::guest());
                return;
            }
            if let Ok(artifact) = &self.artifact
                && !artifact.controls.is_empty()
            {
                if ui.button("Design controls").clicked() {
                    self.presentation = Some(crate::presentation::Editor::new(&self.draft, artifact));
                    self.notice = None;
                }
                if !matches!(self.draft.settings, craft_plugin_review::Settings::Dialogue { .. }) && ui.button("Try panel").clicked() {
                    match crate::presentation::Editor::for_preview(&self.draft, artifact) {
                        Ok(panel) => {
                            self.presentation = Some(panel);
                            self.notice = None;
                        }
                        Err(e) => self.notice = Some(Err(e)),
                    }
                }
            }
            if self.last_formula.is_some()
                && ui.button("Resume formula").on_hover_text("Return to the last formula text. Block and panel edits stay in the draft.").clicked()
            {
                self.notice = None;
                self.editor = self.last_formula.take();
            }
            if self.last_formula.is_none()
                && self.editor.is_none()
                && ui.button("New formula…").on_hover_text("Start a new .live formula or load one for editing").clicked()
            {
                self.notice = None;
                self.begin_edit(TextKind::Formula);
            }
            if ui.button("Try Chromapath example").on_hover_text("Explore a curve, tint pad, switches and dials in an editable Grade panel").clicked()
            {
                match Workspace::example() {
                    Ok(workspace) => self.request(ui.ctx(), Replace::Resume(Box::new(workspace))),
                    Err(e) => self.notice = Some(Err(e)),
                }
            }
        });
        if let Some(editor) = &mut self.presentation {
            let action = editor.toolbar(ui, &self.draft);
            self.panel_action(ui, action);
        } else if !self.editing() {
            ui.horizontal_wrapped(|ui| {
                ui.menu_button("New recipe…", |ui| {
                    egui::ComboBox::from_id_salt("operation").selected_text(self.selected.name()).show_ui(ui, |ui| {
                        for &op in Reference::ALL {
                            ui.selectable_value(&mut self.selected, op, op.name());
                        }
                    });
                    ui.checkbox(&mut self.controls, "With controls");
                    if ui.button("Create draft").clicked() {
                        ui.close();
                        match document::starter(self.selected, self.controls) {
                            Ok(draft) => self.request(ui.ctx(), Replace::Switch(draft, true)),
                            Err(e) => self.notice = Some(Err(e)),
                        }
                    }
                    if ui.button("Bake numeric source…").clicked() {
                        ui.close();
                        match crate::bake::Dialog::choose(self.selected) {
                            Ok(dialog) => self.baker = dialog,
                            Err(e) => self.notice = Some(Err(e)),
                        }
                    }
                    if ui.button("Learn colors…").clicked() {
                        ui.close();
                        match crate::learning::Learner::new() {
                            Ok(learner) => self.learner = Some(learner),
                            Err(e) => self.notice = Some(Err(e)),
                        }
                    }
                });
                ui.menu_button("Templates…", |ui| {
                    if ui.button("Browse and preview…").clicked() {
                        self.gallery = Some(crate::gallery::Gallery::open(ui.ctx(), self.draft.settings.operation()));
                        ui.close();
                        ui.ctx().request_repaint();
                    }
                    ui.menu_button("From sample curve…", |ui| {
                        ui.weak("Start a new recipe from 2–17 triples or the neutral diagonal of a cube.");
                        for &op in Reference::ALL {
                            if ui.button(op.name()).clicked() {
                                ui.close();
                                match document::sampled(op) {
                                    Ok(Some(draft)) => self.request(ui.ctx(), Replace::Switch(draft, false)),
                                    Ok(None) => {}
                                    Err(e) => self.notice = Some(Err(e)),
                                }
                            }
                        }
                    });
                    ui.separator();
                    for &op in Reference::ALL {
                        ui.menu_button(op.name(), |ui| {
                            for example in Template::ALL.iter().filter(|t| t.operation == op) {
                                if ui.button(example.name).on_hover_text(example.description).clicked() {
                                    ui.close();
                                    let id = format!("studio.example.my-{}", example.name.to_ascii_lowercase());
                                    match example.create(&id) {
                                        Ok(draft) => self.start_fork(draft),
                                        Err(e) => self.notice = Some(Err(e)),
                                    }
                                }
                            }
                        });
                    }
                });
                if ui.button("Open or fork…").on_hover_text("Open JSON or .live, fork a package, place solids at OBJ vertices, or grade from .cube or up to four evenly sampled GPL/PAL colors").clicked() {
                    match document::open() {
                        Ok(Some((draft, saved))) => self.request(ui.ctx(), Replace::Switch(draft, saved)),
                        Ok(None) => {}
                        Err(e) => self.notice = Some(Err(e)),
                    }
                }
                if ui.add_enabled(!self.history.is_empty(), egui::Button::new("Undo edit")).clicked() {
                    self.restore(ui.ctx(), false);
                }
                if ui.add_enabled(!self.redo.is_empty(), egui::Button::new("Redo edit")).clicked() {
                    self.restore(ui.ctx(), true);
                }
                if self.view.through.is_some() {
                    ui.add_enabled(false, egui::Button::new("Save for editor…")).on_disabled_hover_text("Select Full stack to export.");
                } else {
                    self.export_pair(ui);
                }
                if ui.add_enabled(self.artifact.is_ok(), egui::Button::new("Save source…")).clicked() {
                    self.save(true);
                }
                if let Ok(artifact) = &self.artifact
                    && artifact.destinations.iter().all(|d| d.compatible.is_err())
                {
                    ui.colored_label(ui.visuals().warn_fg_color, "No compatible editor. See Review for details.");
                }
                if ui.add_enabled(self.artifact.is_ok() && self.view.through.is_none(), egui::Button::new("Export .craftplugin…")).clicked() {
                    self.save(false);
                }
            });
        }
        if let Some(result) = &self.notice {
            match result {
                Ok(message) => {
                    ui.label(message.as_str());
                }
                Err(message) => {
                    ui.colored_label(ui.visuals().error_fg_color, message.as_str());
                }
            }
        }
    }

    fn begin_edit(&mut self, kind: TextKind) {
        match Editor::new(&self.draft, kind) {
            Ok(editor) => self.editor = Some(editor),
            Err(e) => self.notice = Some(Err(e)),
        }
    }

    fn edit_source(&mut self, ui: &mut Ui) -> bool {
        let Some(editor) = &mut self.editor else { return false };
        if matches!(editor.kind, TextKind::Formula) {
            match self.live.edit(ui, editor, self.artifact.is_ok()) {
                live::Action::Stay => {}
                live::Action::Back => {
                    self.last_formula = self.editor.take();
                    self.live = Default::default();
                }
                live::Action::Cancel => {
                    self.editor = None;
                    self.live = Default::default();
                }
                live::Action::Apply(draft) => {
                    self.last_formula = self.editor.take();
                    (self.media, self.view) = self.live.take_sample();
                    self.live = Default::default();
                    self.selected = draft.settings.operation();
                    self.draft = *draft;
                    return true;
                }
            }
            return false;
        }
        ui.heading(if matches!(editor.kind, TextKind::Program) { "Named program" } else { "Recipe JSON" });
        ui.weak("Preview stays on the last applied draft.");
        if matches!(editor.kind, TextKind::Source) && self.draft.lut.is_some() {
            ui.weak("The embedded table stays attached. Detach it before changing operations.");
        }
        egui::ScrollArea::both().id_salt("text").max_height(360.0).show(ui, |ui| {
            if ui
                .add(egui::TextEdit::multiline(&mut editor.text).code_editor().desired_rows(15).desired_width(ui.available_width()).char_limit(65536))
                .changed()
            {
                editor.error = None;
                self.notice = None;
            }
        });
        if let Some(e) = &editor.error {
            ui.colored_label(ui.visuals().error_fg_color, e.as_str());
        }
        let action = ui
            .horizontal(|ui| {
                let apply = ui.button("Apply edits").clicked();
                let cancel = ui.button("Cancel edits").clicked();
                (apply, cancel)
            })
            .inner;
        if action.0 {
            match editor.read(&self.draft) {
                Ok(draft) => {
                    if draft.settings.operation() != self.draft.settings.operation() {
                        self.media = Default::default();
                    }
                    self.selected = draft.settings.operation();
                    self.draft = draft;
                    self.editor = None;
                    self.view = View::default();
                    return true;
                }
                Err(e) => editor.error = Some(e),
            }
        } else if action.1 {
            self.notice = None;
            self.editor = None;
        }
        false
    }

    fn panel_action(&mut self, ui: &Ui, action: Result<crate::presentation::Action, String>) {
        use crate::presentation::Action;
        match action {
            Ok(Action::Stay) => {}
            Ok(Action::Preview(next)) => {
                self.draft = next;
                self.refresh(ui.ctx());
            }
            Ok(Action::Save(next)) => {
                if let Some(completed) = self.presentation.take() {
                    self.remember(completed.source, None);
                }
                self.draft = next;
                self.refresh(ui.ctx());
            }
            Ok(Action::Cancel) => {
                if self.presentation.as_ref().is_some_and(crate::presentation::Editor::dirty) {
                    self.pending = Some(Replace::CancelPanel);
                } else {
                    self.replace(ui.ctx(), Replace::CancelPanel);
                }
            }
            Err(e) => self.notice = Some(Err(e)),
        }
    }

    fn properties(&mut self, ui: &mut Ui) -> bool {
        if let Some(editor) = &mut self.presentation {
            let action = editor.edit(ui, &self.draft, &mut self.preview, &mut self.view);
            self.panel_action(ui, action);
            return false;
        }
        if let Some(workspace) = self.blocks.as_mut() {
            use crate::blocks::Action;
            match workspace.show(ui, self.view.time as f32 / 64.0, self.artifact.is_ok()) {
                Action::Stay => {}
                Action::Preview(draft) => {
                    self.draft = draft;
                    self.refresh(ui.ctx());
                }
                Action::Accept => {
                    if let Some(completed) = self.blocks.take() {
                        self.remember(completed.source, None);
                    }
                }
                Action::Cancel => {
                    if let Some(discarded) = self.blocks.take() {
                        self.draft = discarded.original;
                        self.refresh(ui.ctx());
                    }
                }
            }
            return false;
        }
        if self.editor.is_some() {
            return self.edit_source(ui);
        }
        ui.heading(format!("{} defaults", self.draft.settings.operation().name()));
        ui.label("Package ID · use a namespace you own");
        let mut changed = ui.add(egui::TextEdit::singleline(&mut self.draft.id).char_limit(64).desired_width(f32::INFINITY)).changed();
        ui.horizontal(|ui| {
            ui.label("Version");
            for n in &mut self.draft.version {
                changed |= ui.add(egui::DragValue::new(n)).changed();
            }
            ui.weak(format!("API {}.{}", self.draft.api[0], self.draft.api[1]));
        });
        ui.add_space(8.0);
        let inputs = self.artifact.as_ref().ok().and_then(|art| art.inputs);
        let timed = inputs.is_some_and(|info| info.reads_time);
        changed |= widgets::parameters(ui, &mut self.draft.settings, inputs, self.draft.simulation.is_some());
        if changed && self.draft.settings.large_scene() {
            self.draft.api = craft_plugin_review::recipe::API;
        }
        changed |= widgets::tool_defaults(ui, &mut self.draft);
        changed |= crate::passes::edit(ui, &mut self.draft, timed);
        if self.draft.optics.is_some() {
            let mut generated = false;
            ui.collapsing("Generate pass controls", |ui| {
                ui.label("Give each pass three independent controls. This replaces the program, names and panel layout. Current values and named looks must match exactly. Undo edit restores the original.");
                ui.weak("Set the pass order first. A program reads pass positions, so later reordering can change which values it drives.");
                let result = if ui.button("Replace program with pass controls").clicked() {
                    Some(self.draft.with_optical_panel())
                } else {
                    ui.label("Append up to four passes in total. The first grade owns the global settings. Matching variation names switch both looks together.");
                    if ui.button("Append passes and generate controls…").clicked() {
                        document::append_optics(&self.draft)
                    } else {None}
                };
                match result {
                    Some(Ok(next)) => {
                        self.draft = next;
                        self.presentation = Default::default();
                        self.view.through = None;
                        self.variation_name.clear();
                        self.notice = Some(Ok("Generated pass controls. Edit the new panel below.".into()));
                        generated = true;
                    }
                    Some(Err(e)) => self.notice = Some(Err(e)),
                    None=>{}
                }
            });
            if generated {
                return true;
            }
        }
        if self.draft.settings.operation() == Reference::Grade && self.draft.optics.is_none() {
            ui.separator();
            let embedded = self.draft.lut.is_some();
            if embedded {
                ui.label("Embedded look · 17³ RGB · 16 bits per channel");
            }
            ui.weak("Import resamples to 17³ and can change fine color detail. The look runs before the program.");
            ui.horizontal_wrapped(|ui| {
                if ui.button(if embedded { "Replace .cube…" } else { "Attach .cube…" }).clicked() {
                    match document::attach_cube(&self.draft) {
                        Ok(Some(next)) => {
                            self.draft = next;
                            changed = true;
                        }
                        Ok(None) => {}
                        Err(e) => self.notice = Some(Err(e)),
                    }
                }
                if embedded && ui.button("Detach look").clicked() {
                    self.draft.lut = None;
                    changed = true;
                }
                if ui.button("Export grade as .cube…").on_hover_text("Bake all defaults, including the program and strength").clicked() {
                    match document::export_cube(&self.draft) {
                        Ok(Some(message)) => self.notice = Some(Ok(message)),
                        Ok(None) => {}
                        Err(e) => self.notice = Some(Err(e)),
                    }
                }
            });
        }
        if matches!(self.draft.settings.operation(), Reference::Portrait | Reference::Mend | Reference::Beacon) {
            ui.collapsing("Brush pack", |ui| {
                changed |= crate::brushes::edit(ui, &mut self.draft, &mut self.view, &mut self.notice);
            });
        }
        if let Ok(artifact) = &self.artifact
            && (!artifact.controls.is_empty() || !artifact.colors.is_empty())
        {
            ui.separator();
            ui.strong("Package controls");
            for (index, color) in artifact.colors.iter().enumerate() {
                let mut rgb = color.default;
                let picked = ui
                    .horizontal(|ui| {
                        let picked = craft_plugin_review::ColorControl::edit(&mut rgb, |v| ui.color_edit_button_srgb(v).changed());
                        ui.label(color.label.as_str());
                        picked
                    })
                    .inner;
                if picked {
                    match self.draft.set_color(index, rgb) {
                        Ok(()) => changed = true,
                        Err(e) => self.notice = Some(Err(e)),
                    }
                }
            }
            if !artifact.controls.is_empty() {
                if ui.button("Control layout").clicked() {
                    self.presentation = Some(crate::presentation::Editor::new(&self.draft, artifact));
                    self.notice = None;
                    ui.ctx().request_repaint();
                    return changed;
                }
                match crate::presentation::defaults(ui, &self.draft, &artifact.controls) {
                    Ok(Some(next)) => {
                        self.draft = next;
                        changed = true;
                    }
                    Ok(None) => {}
                    Err(e) => self.notice = Some(Err(e)),
                }
            }
            changed |= crate::variations::edit(ui, &mut self.draft, &mut self.variation_name, &mut self.notice);
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            let operation = self.draft.settings.operation();
            if craft_plugin_review::GradientInput::Automatic.supports(operation) {
                let path = matches!(operation, Reference::Beacon | Reference::Formation);
                let available = !path || self.draft.program.is_some() || self.draft.field.is_some();
                if ui
                    .add_enabled(available, egui::Button::new("Edit gradient"))
                    .on_disabled_hover_text("Draw a path first or choose Pendulum or Bridge.")
                    .on_hover_text(if path { "Change tint along the current path." } else { "Map input brightness to a color strip." })
                    .clicked()
                {
                    match crate::blocks::Workspace::gradient(&self.draft) {
                        Ok(workspace) => {
                            self.notice = None;
                            self.blocks = Some(workspace);
                        }
                        Err(e) => self.notice = Some(Err(e)),
                    }
                }
            }
            if craft_plugin_review::Cubic::starter(self.draft.settings.operation()).is_some()
                && ui.button("Draw curve").on_hover_text("Preview a cubic path or palette. Keep it to replace the program.").clicked()
            {
                match crate::blocks::Workspace::curve(&self.draft) {
                    Ok(workspace) => {
                        self.notice = None;
                        self.blocks = Some(workspace);
                    }
                    Err(e) => self.notice = Some(Err(e)),
                }
            }
            if self.draft.optics.is_none()
                && ui.button("Sample curve").on_hover_text("Draw equally spaced samples or edit a generated path.").clicked()
            {
                match crate::blocks::Workspace::sampled(&self.draft) {
                    Ok(workspace) => {
                        self.notice = None;
                        self.blocks = Some(workspace);
                    }
                    Err(e) => self.notice = Some(Err(e)),
                }
            }
            if ui.button("Edit blocks").clicked() {
                match crate::blocks::Workspace::open(&self.draft) {
                    Ok(workspace) => {
                        self.notice = None;
                        self.blocks = Some(workspace);
                    }
                    Err(e) => self.notice = Some(Err(e)),
                }
            }
            if ui
                .add_enabled(self.draft.field.is_none(), egui::Button::new("Edit program"))
                .on_disabled_hover_text("Open Edit blocks to name numbered nodes, or edit the JSON source.")
                .clicked()
            {
                self.begin_edit(TextKind::Program);
            }
            if ui.button("Edit JSON").clicked() {
                self.begin_edit(TextKind::Source);
            }
        });
        if let Some(lines) = &self.draft.program {
            ui.collapsing("Current program", |ui| {
                ui.monospace(lines.join("\n"));
            });
        }
        if !self.saved() {
            ui.weak("Source has unsaved edits.");
        }
        changed
    }

    fn showcase(&mut self, ui: &mut Ui) {
        if let Some(editor) = &self.editor
            && matches!(editor.kind, TextKind::Formula)
        {
            self.live.show(ui, &editor.text);
            return;
        }
        let operation = self.draft.settings.operation();
        ui.heading(format!("Sample · {}", operation.host()));
        if self.media.show(ui, operation, self.artifact.as_ref().is_ok_and(|a| a.reference), self.artifact.as_ref().is_ok_and(|a| a.second_reference))
        {
            self.view.held = 1;
            self.queue(ui.ctx());
            return;
        }
        let artifact = match &self.artifact {
            Ok(artifact) => artifact,
            Err(e) => {
                ui.colored_label(ui.visuals().error_fg_color, e.as_str());
                return;
            }
        };
        let mut changed = widgets::sample_settings(
            ui,
            &mut self.view,
            operation,
            &artifact.brushes,
            self.draft.simulation.is_some() || artifact.inputs.is_some_and(|info| info.reads_time),
        );
        if crate::passes::inspect(ui, &artifact.passes, &mut self.view.through) {
            self.queue(ui.ctx());
            return;
        }
        if artifact.volume {
            changed |= widgets::volume_settings(ui, &mut self.view);
        }
        #[cfg(feature = "gpu-preview")]
        if matches!(operation, Reference::Portrait | Reference::Grade) {
            changed |= ui
                .checkbox(&mut self.view.gpu, "Try GPU for this sample")
                .on_hover_text("Host-generated math only. Unsupported inputs and errors use the CPU.")
                .changed();
        }
        if self.media.current.is_some() && (operation == Reference::Mend || (operation == Reference::Portrait && self.view.paint)) {
            ui.horizontal_wrapped(|ui| {
                for (component, name) in self.view.focus.iter_mut().zip(["Stroke X", "Stroke Y"]) {
                    changed |= ui.add(egui::Slider::new(component, 0.0..=1.0).text(name)).changed();
                }
            });
        }
        let controls = if !self.editing() && operation == Reference::Portrait { artifact.controls.as_slice() } else { &[] };
        if let Some((point, xy)) = self.preview.canvas(ui, &mut self.view, controls) {
            match self.draft.set_point(&point, xy) {
                Ok(()) => {
                    self.remember(artifact.source.clone(), None);
                    self.refresh(ui.ctx());
                }
                Err(e) => self.notice = Some(Err(e)),
            }
            return;
        }
        ui.separator();
        if let Some(field) = &artifact.field {
            ui.label(field.as_str());
        }
        if self.presentation.is_some() {
            ui.weak("The sample follows preview defaults. Save layout to refresh the package review.");
        } else if let Some(name) = self.blocks.as_ref().and_then(crate::blocks::Workspace::inspecting) {
            ui.strong(format!("Selected output · {name}"));
            ui.weak("This sample follows a branch. Return to the full program before keeping changes or exporting.");
        } else {
            ui.strong("Review · Off");
            ui.label(artifact.permission);
            if let Some(cost) = artifact.cost {
                ui.collapsing("Computation cost",|ui|{
                    ui.label(format!("{} CPU registers · {} bytes of register storage",cost.registers,cost.scratch_bytes));
                    ui.label(format!("{} per sample · {} constant across the run · {} per time step",cost.per_lane,cost.invariant,cost.registers-cost.per_lane-cost.invariant));
                    ui.label(format!("{} unused blocks · {} repeated expressions shared",cost.unused,cost.shared));
                    ui.weak("Estimates at package defaults. The admission limit counts all declared blocks. Image buffers and native staging are separate.");
                    if operation==Reference::Dialogue{
                        ui.weak("Shot timing changes reuse up to 96,000 bytes of votes. Editing package controls replaces them.");
                        if artifact.volume {ui.weak("A separate Volume grant adds up to 96,000 bytes of fade cues. The same field pass feeds both edits.");}
                    }
                });
            }
            if let Some(budget) = artifact.budget {
                let bounds = &mut self.bounds;
                ui.collapsing("Check selection size", |ui| {
                    ui.weak("Use the bounding rectangle in pixels. Plane sizes exclude paint, thumbnails, GPU buffers and editor staging.");
                    for (value, axis) in bounds.iter_mut().zip(["Width", "Height"]) {
                        ui.add(egui::Slider::new(value, 2..=65536).logarithmic(true).text(axis));
                    }
                    ui.horizontal_wrapped(|ui| {
                        for size in [[1024, 1024], [1920, 1080], [3840, 2160]] {
                            if ui.button(format!("{} × {}", size[0], size[1])).clicked() {
                                *bounds = size;
                            }
                        }
                    });
                    match budget.estimate(*bounds) {
                        Ok(fit) if fit.fits() => {
                            ui.label(fit.to_string());
                        }
                        Ok(fit) => {
                            ui.colored_label(ui.visuals().warn_fg_color, fit.to_string());
                            if ui.button("Use suggested size").clicked() {
                                *bounds = fit.suggested;
                            }
                        }
                        Err(reason) => {
                            ui.label(reason);
                        }
                    }
                });
            }
            for target in &artifact.destinations {
                match &target.compatible {
                    Ok(()) => {
                        ui.label(format!("{} · {}", target.editor, target.menu.replace(" → ", " / ")));
                        ui.weak(target.selection);
                    }
                    Err(e) => {
                        ui.colored_label(ui.visuals().warn_fg_color, format!("{} cannot import this package. {e}", target.editor));
                    }
                }
            }
            ui.small(format!("SHA-256  {}", artifact.status.digest));
        }
        if self.presentation.is_some() {
            ui.separator();
            ui.strong("Package destinations");
            for d in &artifact.destinations {
                match &d.compatible {
                    Ok(()) => {
                        ui.label(format!("{} · {}", d.editor, d.menu.replace(" → ", " / ")));
                    }
                    Err(reason) => {
                        ui.colored_label(ui.visuals().warn_fg_color, format!("{} · {reason}", d.editor));
                    }
                }
            }
        } else if self.editing() && self.draft.optics.is_some() {
            ui.label(crate::passes::GUIDE);
        } else if self.editing() {
            ui.separator();
            widgets::guide(ui, operation);
        } else {
            ui.collapsing("Expression guide", |ui| widgets::guide(ui, operation));
        }
        if changed {
            self.queue(ui.ctx());
        }
    }
}

impl eframe::App for Studio {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        if !self.closing && ui.input(|i| i.viewport().close_requested()) {
            if let Some(dialog) = self.baker.as_ref().filter(|dialog| dialog.busy()) {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::CancelClose);
                dialog.cancel();
            } else if self.should_confirm_discard() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.pending = Some(Replace::Close);
            }
        }
        if ui.ctx().drag_started_id().is_some() || (ui.ctx().dragged_id().is_none() && ui.ctx().drag_stopped_id().is_none()) {
            self.gesture = None;
        }
        if !self.library.visible() {
            self.update_sample(ui.ctx());
        }
        egui::CentralPanel::default().show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(10.0, 8.0);
            ui.spacing_mut().interact_size.y = 24.0;
            if self.pending.is_some() {
                if matches!(self.pending, Some(Replace::CancelPanel)) {
                    ui.heading("Discard panel edits?");
                    ui.label("This restores the values and styles from when you opened the panel. Saved workspace files stay unchanged.");
                } else {
                    ui.heading("Discard unsaved changes?");
                    if self.presentation.is_some() {
                        ui.label("Keep editing to save a workspace or apply the panel with Save layout before exporting.");
                    }
                }
                if self.suite.as_ref().is_some_and(suite::Designer::dirty) {
                    ui.label("Closing will discard the unsaved suite and its package order.");
                }
                if self.tools.as_ref().is_some_and(tools::Designer::dirty) {
                    ui.label("Closing will discard your tool edits, including unfinished JSON.");
                }
                if self.last_formula.as_ref().is_some_and(|e| e.formula_dirty) {
                    ui.label("Resume formula and save the .live text to keep comments and loops.");
                }
                if self.editor.as_ref().is_some_and(|e| e.formula_dirty) {
                    ui.label("Choose Keep editing and Save formula as… to keep your text.");
                }
                if ui.button("Keep editing").clicked() {
                    self.pending = None;
                }
                if ui.button("Discard changes").clicked()
                    && let Some(action) = self.pending.take()
                {
                    self.replace(ui.ctx(), action);
                }
                return;
            }
            if self.library.visible() {
                self.library.show(ui);
                return;
            }
            if let Some(suite) = &mut self.suite {
                if egui::ScrollArea::vertical().id_salt("suite").show(ui, |ui| suite.show(ui)).inner {
                    self.suite = None;
                    ui.ctx().request_repaint();
                }
                return;
            }
            if let Some(tools) = &mut self.tools {
                if egui::ScrollArea::vertical().id_salt("tools").show(ui, |ui| tools.show(ui)).inner {
                    self.tools = None;
                    ui.ctx().request_repaint();
                }
                return;
            }
            if let Some(cards) = &mut self.cards {
                if egui::ScrollArea::vertical().id_salt("cards").show(ui, |ui| cards.show(ui)).inner {
                    self.cards = None;
                    ui.ctx().request_repaint();
                }
                return;
            }
            if let Some(dialog) = &mut self.baker {
                use crate::bake::Action;
                match egui::ScrollArea::vertical().id_salt("bake").show(ui, |ui| dialog.show(ui)).inner {
                    Action::Stay => return,
                    Action::Back => self.baker = None,
                    Action::Use(draft) => {
                        self.baker = None;
                        self.request(ui.ctx(), Replace::Switch(draft, false));
                    }
                }
                ui.ctx().request_repaint();
                return;
            }
            if let Some(learner) = &mut self.learner {
                use crate::learning::Action;
                let action = egui::ScrollArea::vertical().id_salt("learn").show(ui, |ui| learner.show(ui)).inner;
                match action {
                    Action::Stay => return,
                    Action::Back => self.learner = None,
                    Action::Use(draft) => {
                        self.learner = None;
                        self.request(ui.ctx(), Replace::Switch(draft, false));
                    }
                }
                ui.ctx().request_repaint();
                return;
            }
            if let Some(fork) = &mut self.fork {
                match egui::ScrollArea::vertical().id_salt("template-copy").show(ui, |ui| fork.show(ui, &self.draft.id)).inner {
                    fork::Action::Stay => return,
                    fork::Action::Back => self.fork = None,
                    fork::Action::Create(draft) => {
                        self.fork = None;
                        self.request(ui.ctx(), Replace::Switch(draft, false));
                    }
                }
                ui.ctx().request_repaint();
                return;
            }
            if let Some(gallery) = &mut self.gallery {
                match gallery.show(ui) {
                    crate::gallery::Action::Stay => return,
                    crate::gallery::Action::Back => self.gallery = None,
                    crate::gallery::Action::Use(draft) => {
                        self.gallery = None;
                        self.start_fork(draft);
                    }
                }
                ui.ctx().request_repaint();
                return;
            }
            self.drop_file(ui);
            if self.pending.is_some() {
                ui.ctx().request_repaint();
                return;
            }
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                self.toolbar(ui);
            });
            if self.pending.is_some()
                || self.library.visible()
                || self.fork.is_some()
                || self.gallery.is_some()
                || self.cards.is_some()
                || self.tools.is_some()
                || self.suite.is_some()
            {
                ui.ctx().request_repaint();
                return;
            }
            ui.separator();
            ui.columns(2, |columns| {
                egui::ScrollArea::vertical()
                    .id_salt(("controls", self.editor.is_some(), self.presentation.as_ref().map(|p| (p.position().0, p.reviewing()))))
                    .show(&mut columns[0], |ui| {
                        if self.properties(ui) {
                            if let Ok(artifact) = &mut self.artifact {
                                let source = std::mem::take(&mut artifact.source);
                                self.remember(source, ui.ctx().dragged_id().or_else(|| ui.ctx().drag_stopped_id()));
                            }
                            self.refresh(ui.ctx());
                        }
                    });
                egui::ScrollArea::vertical().id_salt(("preview", self.editor.is_some())).show(&mut columns[1], |ui| self.showcase(ui));
            });
        });
    }
}
