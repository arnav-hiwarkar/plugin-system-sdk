mod fragment;
mod graph;

use craft_plugin_review::{Block, Combine, Draft, Op, Template, reference::Reference};
use eframe::egui::{self, Ui};

pub enum Action {
    Stay,
    Preview(Draft),
    Accept,
    Cancel,
}

enum Pad {
    Curve(crate::curve::Pad),
    Sampled(crate::sampled::Pad),
    Gradient(crate::gradient::Pad),
}

pub struct Workspace {
    pub original: Draft,
    pub source: Vec<u8>,
    blocks: Vec<Block>,
    pad: Option<Pad>,
    fragment: Option<fragment::Panel>,
    graph: Option<graph::Panel>,
    selected: usize,
    dirty: bool,
    detach: bool,
    pair: crate::variations::Pair,
    compact: Option<Result<Vec<Block>, String>>,
    solo: bool,
    error: Option<String>,
    import_error: Option<String>,
    programs: Option<Vec<(Template, bool)>>,
}

impl Workspace {
    pub fn open(draft: &Draft) -> Result<Self, String> {
        let blocks = draft.blocks()?;
        Ok(Self {
            original: draft.clone(),
            source: draft.source()?,
            pad: None,
            fragment: None,
            graph: None,
            selected: blocks.len().saturating_sub(1),
            blocks,
            dirty: false,
            detach: false,
            pair: Default::default(),
            compact: None,
            solo: false,
            error: None,
            import_error: None,
            programs: None,
        })
    }

    pub fn curve(draft: &Draft) -> Result<Self, String> {
        let mut workspace = Self::open(draft)?;
        workspace.detach = craft_plugin_review::Cubic::from_blocks(draft.settings.operation(), &workspace.blocks).is_none();
        workspace.pad = Some(Pad::Curve(crate::curve::Pad::open(draft.settings.operation(), &workspace.blocks)?));
        Ok(workspace)
    }

    pub fn sampled(draft: &Draft) -> Result<Self, String> {
        if draft.optics.is_some() {
            return Err("Optical stacks use pass indices. Choose a color Grade for sample curves.".into());
        }
        let mut workspace = Self::open(draft)?;
        let pad = crate::sampled::Pad::open(draft.settings.operation(), &workspace.blocks);
        workspace.detach = pad.replaces_program();
        workspace.pad = Some(Pad::Sampled(pad));
        Ok(workspace)
    }

    pub fn gradient(draft: &Draft) -> Result<Self, String> {
        let mut workspace = Self::open(draft)?;
        let pad = crate::gradient::Pad::open(draft.settings.operation(), &workspace.blocks)?;
        workspace.detach = pad.replaces_program();
        workspace.pad = Some(Pad::Gradient(pad));
        Ok(workspace)
    }

    fn rebuild(&self, blocks: &[Block]) -> Result<Draft, String> {
        if self.detach && !self.original.variations.is_empty() {
            let mut base = self.original.clone();
            base.variations.clear();
            base.with_blocks(blocks)
        } else {
            self.original.with_blocks(blocks)
        }
    }

    fn unique_name(&self) -> String {
        let mut i = self.blocks.len();
        while self.blocks.iter().any(|b| b.name == format!("n{i}")) {
            i += 1;
        }
        format!("n{i}")
    }

    fn insert(&mut self, index: usize, op: Op) {
        let mut block = Block::new(self.unique_name(), op);
        block.inputs = [index.saturating_sub(1) as u8; 3];
        if op == Op::Mix {
            block.inputs = [0, index.saturating_sub(2) as u8, index.saturating_sub(1) as u8];
        }
        for later in &mut self.blocks[index..] {
            for source in &mut later.inputs[..later.op.ports().len()] {
                if usize::from(*source) >= index {
                    *source += 1;
                }
            }
        }
        self.blocks.insert(index, block);
        self.selected = index;
    }

    fn remove(&mut self) {
        self.blocks.remove(self.selected);
        for later in &mut self.blocks[self.selected..] {
            for source in &mut later.inputs[..later.op.ports().len()] {
                if usize::from(*source) > self.selected {
                    *source -= 1;
                }
            }
        }
        self.selected = self.selected.min(self.blocks.len().saturating_sub(1));
    }

    fn can_swap(&self, left: usize) -> bool {
        self.blocks.get(left + 1).is_some_and(|right| right.op != Op::Outputs && !right.inputs[..right.op.ports().len()].contains(&(left as u8)))
    }

    fn swap(&mut self, next: usize) {
        let left = next.min(self.selected);
        self.blocks.swap(left, left + 1);
        for b in &mut self.blocks[left + 2..] {
            for index in &mut b.inputs[..b.op.ports().len()] {
                if usize::from(*index) == left {
                    *index += 1;
                } else if usize::from(*index) == left + 1 {
                    *index -= 1;
                }
            }
        }
        self.selected = next;
    }

    fn inspected(&self) -> Option<usize> {
        (self.solo && self.selected < self.blocks.len()).then_some(self.selected)
    }

    pub fn inspecting(&self) -> Option<&str> {
        self.inspected().map(|index| self.blocks[index].name.as_str())
    }

    fn compact_tools(&mut self, ui: &mut Ui) -> bool {
        if self.solo || self.blocks.len() < 2 {
            return false;
        }
        let mut accept = false;
        ui.collapsing("Share repeated blocks", |ui| {
            if self.compact.is_none() {
                self.compact = Some(self.rebuild(&self.blocks).and_then(|draft| draft.compact()?.blocks()));
            }
            match &self.compact {
                Some(Ok(next)) if next.len() < self.blocks.len() => {
                    ui.weak("Remove unused blocks and link repeated expressions, including identical constants. Live sliders and colors stay independent.");
                    accept = ui.button(format!("Preview compact program · {} to {} blocks", self.blocks.len(), next.len())).clicked();
                }
                Some(Err(e)) => {
                    ui.colored_label(ui.visuals().error_fg_color, e.as_str());
                }
                _ => {
                    ui.weak("All blocks are in use and already shared.");
                }
            }
        });
        if accept && let Some(Ok(next)) = self.compact.take() {
            self.blocks = next;
            self.selected = self.blocks.len() - 1;
            return true;
        }
        false
    }

    fn branch_tools(&mut self, ui: &mut Ui) -> bool {
        if self.blocks.is_empty() {
            self.solo = false;
            return false;
        }
        ui.checkbox(&mut self.solo, "Preview selected block").on_hover_text("Follow the selected output without changing the final program.");
        let index = self.inspected().unwrap_or(self.blocks.len() - 1);
        let Ok(active) = Block::dependencies(&self.blocks, index) else { return false };
        let unused = self.blocks.len() - active.count_ones() as usize;
        if unused == 0 {
            return false;
        }
        let action = if self.solo { "Extract selected branch" } else { "Remove unused blocks" };
        if ui
            .button(format!("{action} · remove {unused}"))
            .on_hover_text("Also removes controls outside the branch. Cancel restores all original blocks.")
            .clicked()
            && let Ok(branch) = Block::branch(&self.blocks, index)
        {
            self.blocks = branch;
            self.selected = self.blocks.len() - 1;
            self.solo = false;
            return true;
        }
        false
    }

    fn list(&mut self, ui: &mut Ui) {
        ui.label(format!("{} of {} blocks · last block is the output", self.blocks.len(), Block::LIMIT));
        if self.blocks.is_empty() {
            ui.weak("There is no custom program. Add the adapter input to start.");
            return;
        }
        let output = self.inspected().unwrap_or(self.blocks.len() - 1);
        let active = Block::dependencies(&self.blocks, output).unwrap_or(u128::MAX);
        egui::ScrollArea::vertical().id_salt("block-list").max_height(225.0).show(ui, |ui| {
            for (index, b) in self.blocks.iter().enumerate() {
                let mut row = format!("{:02}   {}   ·   {}", index + 1, b.name, b.op.name());
                for (i, &r) in b.inputs[..b.op.ports().len()].iter().enumerate() {
                    row.push_str(if i == 0 { "  " } else { ", " });
                    row.push_str(&self.blocks[usize::from(r)].name);
                }
                if index == output {
                    row.push_str(if self.solo { "  > sample" } else { "  > output" });
                } else if active & (1u128 << index) == 0 {
                    row.push_str(if self.solo { "  · outside branch" } else { "  · unused" });
                }
                if ui.selectable_label(self.selected == index, row).clicked() {
                    self.selected = index;
                }
            }
        });
    }

    fn tools(&mut self, ui: &mut Ui) -> bool {
        let mut changed = false;
        let end = self.blocks.len();
        let dialogue = self.original.settings.operation() == Reference::Dialogue;
        let multi = self.blocks.last().is_some_and(|b| b.op == Op::Outputs);
        let insert = end - usize::from(multi);
        let used = self.blocks.iter().any(|b| b.inputs[..b.op.ports().len()].contains(&(self.selected as u8)));
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(end < Block::LIMIT, |ui| {
                if ui.button("Add block").clicked() {
                    self.insert(insert, if end == 0 { Op::Source } else { Op::Abs });
                    changed = true;
                } else if ui.add_enabled(end > 0, egui::Button::new("Insert before")).clicked() {
                    self.insert(self.selected, Op::Value);
                    changed = true;
                } else if ui.add_enabled(end > 0, egui::Button::new("Add slider")).clicked() {
                    self.insert(insert, Op::Slider);
                    changed = true;
                } else if ui
                    .add_enabled(!multi && end >= 3 && self.blocks.first().is_some_and(|b| b.op == Op::Source), egui::Button::new("Blend with input"))
                    .on_hover_text("Mix the first block and the previous result using the last block as the amount.")
                    .clicked()
                {
                    self.insert(end, Op::Mix);
                    changed = true;
                } else if self.original.settings.operation() == Reference::Portrait
                    && ui
                        .button("Add focus")
                        .on_hover_text("Confine this effect to a feathered oval. Drag Focus in the sample after keeping the program.")
                        .clicked()
                {
                    match self.rebuild(&self.blocks).and_then(|draft| draft.with_focus()).and_then(|next| next.blocks()) {
                        Ok(blocks) => {
                            self.blocks = blocks;
                            self.selected = self.blocks.len() - 1;
                            self.import_error = None;
                            self.solo = false;
                            changed = true;
                        }
                        Err(e) => self.import_error = Some(e),
                    }
                } else if end > 0
                    && self.original.settings.operation() == Reference::Formation
                    && !self.blocks.iter().any(|b| b.op == Op::Time)
                    && ui
                        .add_enabled(end + 8 <= Block::LIMIT, egui::Button::new("Animate orbit"))
                        .on_hover_text("Rotate the path about its center over the selected layer span. Keep tint and shape.")
                        .on_disabled_hover_text("Free eight blocks for an orbit.")
                        .clicked()
                {
                    match self.rebuild(&self.blocks).and_then(|draft| draft.with_orbit()).and_then(|next| next.blocks()) {
                        Ok(blocks) => {
                            self.blocks = blocks;
                            self.selected = self.blocks.len() - 1;
                            self.import_error = None;
                            self.solo = false;
                            changed = true;
                        }
                        Err(e) => self.import_error = Some(e),
                    }
                } else if !multi
                    && (dialogue
                        || (end > 0 && matches!(self.original.settings.operation(), Reference::Beacon | Reference::Formation | Reference::Pulse)))
                    && ui
                        .add_enabled(
                            end + if dialogue { 9 } else { 3 } <= Block::LIMIT,
                            egui::Button::new(if dialogue { "Add ducking" } else { "Add appearance" }),
                        )
                        .on_hover_text(if dialogue {
                            "Keep the camera rule and shape a separate Volume proposal."
                        } else {
                            "Keep the first output and add two neutral outputs."
                        })
                        .on_disabled_hover_text(if dialogue { "Free nine blocks for ducking." } else { "Free three blocks to add appearance." })
                        .clicked()
                {
                    match self
                        .rebuild(&self.blocks)
                        .and_then(|draft| if dialogue { draft.with_ducking() } else { draft.with_appearance() })
                        .and_then(|next| next.blocks())
                    {
                        Ok(blocks) => {
                            self.blocks = blocks;
                            self.selected = self.blocks.len() - 1;
                            self.import_error = None;
                            self.solo = false;
                            changed = true;
                        }
                        Err(e) => self.import_error = Some(e),
                    }
                }
            });
            if ui.add_enabled(!changed && self.selected > 0 && self.can_swap(self.selected - 1), egui::Button::new("Earlier")).clicked() {
                self.swap(self.selected - 1);
                changed = true;
            }
            if ui.add_enabled(!changed && self.can_swap(self.selected), egui::Button::new("Later")).clicked() {
                self.swap(self.selected + 1);
                changed = true;
            }
            if ui
                .add_enabled(!changed && end > 0 && !used, egui::Button::new("Remove"))
                .on_disabled_hover_text("Reconnect every block that uses this one before removing it.")
                .clicked()
            {
                self.remove();
                changed = true;
            }
        });
        changed
    }

    fn reuse(&mut self, ui: &mut Ui) -> bool {
        let target = self.original.settings.operation();
        let mut choice = None;
        ui.menu_button("Reuse program…", |ui| {
            ui.weak("Copy blocks and controls only. Keep this draft’s settings and resources.");
            let programs = self.programs.get_or_insert_with(|| {
                Template::ALL
                    .iter()
                    .copied()
                    .filter(|t| Combine::Replace.supports(target, t.operation))
                    .filter_map(|t| {
                        let blocks = t.create("studio.example.source").and_then(|draft| draft.blocks()).ok()?;
                        let multi = blocks.last()?.op == Op::Outputs;
                        if (multi && target != t.operation)
                            || blocks.iter().any(|b| {
                                (b.op.portrait_only() && target != Reference::Portrait)
                                    || (b.op.formation_only() && target != Reference::Formation)
                                    || (b.op.pulse_only() && target != Reference::Pulse)
                            })
                        {
                            return None;
                        }
                        Some((t, multi))
                    })
                    .collect()
            });
            for (mode, title) in [
                (Combine::Replace, "Replace blocks"),
                (Combine::Then, "Run after"),
                (Combine::Blend, "Blend outputs"),
                (Combine::Appearance, "Copy appearance"),
            ] {
                if (mode == Combine::Blend && self.blocks.last().is_some_and(|b| b.op == Op::Outputs))
                    || (mode != Combine::Replace && self.blocks.is_empty())
                    || !mode.supports(target, target)
                {
                    continue;
                }
                ui.menu_button(title, |ui| {
                    if ui.button("From file…").clicked() {
                        choice = Some((mode, None));
                        ui.close();
                    }
                    for (template, multi) in programs.iter() {
                        if !mode.supports(target, template.operation)
                            || (mode == Combine::Blend && *multi)
                            || (mode == Combine::Appearance && !*multi)
                        {
                            continue;
                        }
                        let label = format!("{} · {}", template.operation.name(), template.name);
                        if ui.button(label).on_hover_text(template.description).clicked() {
                            choice = Some((mode, Some(*template)));
                            ui.close();
                        }
                    }
                });
            }
        });
        let Some((mode, template)) = choice else { return false };
        let next = (|| -> Result<Option<Vec<Block>>, String> {
            let draft = if mode == Combine::Replace { self.original.clone() } else { self.rebuild(&self.blocks)? };
            let combined = if let Some(t) = template {
                draft.combine(&t.create("studio.example.source")?, mode)?
            } else {
                let Some(path) = rfd::FileDialog::new().add_filter("Recipe or package", &["json", "craftplugin"]).pick_file() else {
                    return Ok(None);
                };
                let bytes = craft_ext::bounded(&path, craft_plugin_review::glow::MAX_PACKAGE_BYTES).map_err(|e| e.to_string())?;
                draft.combine_bytes(&bytes, mode)?
            };
            combined.blocks().map(Some)
        })();
        match next {
            Ok(Some(blocks)) => {
                self.detach |= mode == Combine::Replace;
                self.selected = blocks.len().saturating_sub(1);
                self.blocks = blocks;
                true
            }
            Ok(None) => false,
            Err(e) => {
                self.import_error = Some(e);
                false
            }
        }
    }

    fn edit_list(&mut self, ui: &mut Ui) -> bool {
        ui.heading("Program blocks");
        ui.weak("Keep program saves one undoable draft edit. Cancel restores the previous program.");
        if !self.original.variations.is_empty() {
            ui.weak("Variations follow matching labels and types. New controls start at their defaults. Removing or renaming a control drops its saved values. Replacing the program clears variations.");
        }
        let mut changed = self.reuse(ui);
        if !self.detach && self.pair.requested(ui, &self.original) {
            match self.rebuild(&self.blocks).and_then(|draft| self.pair.build(draft, &self.original.variations)) {
                Ok(blocks) => {
                    self.blocks = blocks;
                    self.selected = self.blocks.len().saturating_sub(1);
                    self.detach = true;
                    self.solo = false;
                    changed = true;
                }
                Err(e) => self.import_error = Some(e),
            }
        }
        if let Some(e) = &self.import_error {
            ui.colored_label(ui.visuals().error_fg_color, e.as_str());
        }
        ui.horizontal(|ui| {
            if ui.selectable_label(self.graph.is_none(), "List").clicked() {
                self.graph = None;
            }
            if ui.selectable_label(self.graph.is_some(), "Graph").clicked() && self.graph.is_none() {
                let mut panel = graph::Panel::default();
                panel.predict(self.rebuild(&self.blocks).as_ref().ok());
                self.graph = Some(panel);
            }
        });
        if let Some(panel) = &mut self.graph {
            if !changed {
                changed |= panel.show(ui, &mut self.blocks, &mut self.selected, self.original.settings.operation());
            }
        } else {
            self.list(ui);
        }
        changed |= self.tools(ui);
        changed |= self.branch_tools(ui);
        if !changed {
            changed = self.compact_tools(ui);
        }
        if !self.blocks.is_empty() {
            let (prior, tail) = self.blocks.split_at_mut(self.selected);
            let op = self.original.settings.operation();
            let last = tail.len() == 1;
            ui.separator();
            changed |= ui.push_id(("block", self.selected), |ui| properties(ui, prior, &mut tail[0], op, last)).inner;
        }
        if !changed
            && self.blocks.get(self.selected).is_some_and(|b| b.op != Op::Outputs)
            && ui.button("Fragments…").on_hover_text("Connect a reusable calculation here or save this branch with named inputs.").clicked()
        {
            match fragment::Panel::open(&self.blocks, self.selected) {
                Ok(panel) => {
                    self.fragment = Some(panel);
                    ui.ctx().request_repaint();
                }
                Err(e) => self.import_error = Some(e),
            }
        }
        changed
    }

    pub fn show(&mut self, ui: &mut Ui, time: f32, valid: bool) -> Action {
        let inspected = self.inspected();
        let changed = if let Some(mut panel) = self.fragment.take() {
            match panel.show(ui, &self.blocks, || self.rebuild(&self.blocks)) {
                fragment::Choice::Stay => {
                    self.fragment = Some(panel);
                    return Action::Stay;
                }
                fragment::Choice::Back => {
                    ui.ctx().request_repaint();
                    return Action::Stay;
                }
                fragment::Choice::Insert(next, index) => {
                    self.blocks = next;
                    self.selected = index;
                    self.solo = false;
                    true
                }
            }
        } else if let Some(pad) = &mut self.pad {
            let result = match pad {
                Pad::Curve(pad) => pad.show(ui, time).then(|| pad.curve.blocks(self.original.settings.operation())),
                Pad::Sampled(pad) => pad.show(ui).then(|| pad.blocks()),
                Pad::Gradient(pad) => pad.show(ui, time).then(|| pad.blocks()),
            };
            let changed = match result {
                Some(Ok(blocks)) => {
                    self.selected = blocks.len().saturating_sub(1);
                    self.blocks = blocks;
                    true
                }
                Some(Err(e)) => {
                    self.error = Some(e);
                    false
                }
                None => false,
            };
            if ui.add_enabled(!changed && self.error.is_none(), egui::Button::new("Continue in blocks")).clicked() {
                self.pad = None;
            }
            changed
        } else {
            self.edit_list(ui)
        };
        if changed {
            self.compact = None;
        }
        if changed || inspected != self.inspected() {
            self.import_error = None;
            self.dirty |= changed;
            let full = (changed && self.graph.is_some()).then(|| self.rebuild(&self.blocks));
            if let (Some(panel), Some(result)) = (&mut self.graph, &full) {
                panel.predict(result.as_ref().ok());
            }
            let preview = match self.inspected() {
                Some(index) => Block::branch(&self.blocks, index).and_then(|branch| self.rebuild(&branch)),
                None if !self.dirty => Ok(self.original.clone()),
                None => full.unwrap_or_else(|| self.rebuild(&self.blocks)),
            };
            match preview {
                Ok(draft) => {
                    self.error = None;
                    ui.ctx().request_repaint();
                    return Action::Preview(draft);
                }
                Err(e) => self.error = Some(e),
            }
        }
        if let Some(e) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, e.as_str());
            ui.weak("Showing the last valid program.");
        }
        ui.horizontal(|ui| {
            if ui
                .add_enabled(valid && self.dirty && self.error.is_none() && !self.solo, egui::Button::new("Keep program"))
                .on_disabled_hover_text("Return to the full program and resolve any errors before keeping edits.")
                .clicked()
            {
                Action::Accept
            } else if ui.button("Cancel").clicked() {
                Action::Cancel
            } else {
                Action::Stay
            }
        })
        .inner
    }
}

fn port_names(op: Op, target: Reference) -> &'static [&'static str] {
    if op == Op::Outputs && target == Reference::Dialogue {
        &["votes", "mics", "fade"][..]
    } else if op == Op::Outputs && target == Reference::Pulse {
        &["weights", "color", "tone"][..]
    } else {
        op.ports()
    }
}

fn properties(ui: &mut Ui, prior: &[Block], b: &mut Block, target: Reference, last: bool) -> bool {
    let mut changed = false;
    let old = b.op;
    ui.horizontal_wrapped(|ui| {
        ui.label("Name");
        changed |= ui.add(egui::TextEdit::singleline(&mut b.name).char_limit(32).desired_width(140.0)).changed();
        egui::ComboBox::from_id_salt("operator").selected_text(b.op.name()).show_ui(ui, |ui| {
            for &op in Op::ALL {
                if (op == Op::Outputs
                    && (!last || !matches!(target, Reference::Beacon | Reference::Formation | Reference::Pulse | Reference::Dialogue)))
                    || (op.portrait_only() && target != Reference::Portrait)
                    || (op.formation_only() && target != Reference::Formation)
                    || (op.pulse_only() && target != Reference::Pulse)
                    || (prior.is_empty() && !op.ports().is_empty())
                {
                    continue;
                }
                ui.selectable_value(&mut b.op, op, op.name()).on_hover_text(op.help());
            }
        });
    });
    if old != b.op {
        for r in &mut b.inputs[old.ports().len()..] {
            *r = prior.len().saturating_sub(1) as u8;
        }
        match b.op {
            Op::Slider => {
                b.kind = Default::default();
                let v = b.value[0];
                b.value = [v, v.min(0.0), v.max(1.0)];
            }
            Op::Color => {
                if old == Op::Value || old == Op::Slider {
                    b.value = [b.value[0]; 3];
                }
                b.value = b.value.map(|v| v.clamp(0.0, 1.0));
            }
            Op::Vector if old == Op::Value || old == Op::Slider => b.value = [b.value[0]; 3],
            _ => {}
        }
        changed = true;
    }
    ui.weak(b.op.help());
    if b.op == Op::Outputs {
        ui.weak(if target == Reference::Formation {
            "Shape = size fraction, pitch, roll. Aim the last two at 0.5 for no extra rotation."
        } else if target == Reference::Dialogue {
            "Votes = camera gains A, B and gate. Mics = volume detector gains A, B and gate. Fade = depth, attack and release. Times map to 100–1000 ms."
        } else if target == Reference::Pulse {
            "Color = temperature, tint, saturation. Tone = contrast, highlights, shadows. Neutral is 0.5 in every channel."
        } else {
            "Shape = size, streak and ring fractions. Use 1 for the full setting."
        });
    }
    let ports = port_names(b.op, target);
    for (i, label) in ports.iter().enumerate() {
        let input = &mut b.inputs[i];
        let selected = prior.get(usize::from(*input)).map_or("Choose…", |p| p.name.as_str());
        ui.horizontal(|ui| {
            ui.label(*label);
            egui::ComboBox::from_id_salt(("port", i)).selected_text(selected).show_ui(ui, |ui| {
                for (index, p) in prior.iter().enumerate() {
                    changed |= ui.selectable_value(input, index as u8, format!("{} · {}", p.name, p.op.name())).changed();
                }
            });
        });
    }
    let fields: &[&str] = match b.op {
        Op::Slider => {
            changed |= control_kind(ui, b);
            if matches!(b.kind, craft_plugin_review::ControlKind::Integer | craft_plugin_review::ControlKind::Continuous) {
                &["Default", "Min", "Max"]
            } else {
                &[]
            }
        }
        Op::Vector => &["X", "Y", "Z"],
        Op::Color => &["Red", "Green", "Blue"],
        Op::Value => &["Value"],
        _ => &[],
    };
    if !fields.is_empty() {
        ui.horizontal_wrapped(|ui| {
            let limit = if b.op == Op::Color { 0.0..=1.0 } else { -65536.0..=65536.0 };
            for (v, label) in b.value.iter_mut().zip(fields) {
                ui.label(*label);
                if b.op == Op::Slider && b.kind == craft_plugin_review::ControlKind::Integer {
                    let mut n = *v as i32;
                    if ui.add(egui::DragValue::new(&mut n).range(-65536..=65536)).changed() {
                        *v = n as f32;
                        changed = true;
                    }
                } else {
                    changed |= ui.add(egui::DragValue::new(v).range(limit.clone()).speed(0.01)).changed();
                }
            }
            if matches!(b.op, Op::Vector | Op::Color) && b.value.iter().all(|v| (0.0..=1.0).contains(v)) {
                changed |= craft_plugin_review::ColorControl::edit(&mut b.value, |rgb| ui.color_edit_button_srgb(rgb).changed());
            }
        });
    }
    if matches!(b.op, Op::Slider | Op::Color) {
        ui.horizontal(|ui| {
            ui.label("Control label");
            changed |= ui.add(egui::TextEdit::singleline(&mut b.label).hint_text(b.name.as_str()).char_limit(32)).changed();
        });
    }
    changed
}

fn control_kind(ui: &mut Ui, b: &mut Block) -> bool {
    use craft_plugin_review::ControlKind::*;
    let old = match &b.kind {
        Continuous => 0,
        Integer => 1,
        Toggle => 2,
        Choice(_) => 3,
    };
    let mut style = old;
    ui.horizontal_wrapped(|ui| {
        for (i, title) in ["Slider", "Integer", "Toggle", "Choice"].iter().enumerate() {
            ui.selectable_value(&mut style, i, *title);
        }
    });
    let mut changed = style != old;
    if changed {
        let [v, lo, hi] = b.value;
        b.kind = match style {
            0 => Continuous,
            1 => {
                b.value = [v.round(), lo.floor(), hi.ceil()];
                Integer
            }
            2 => {
                b.value = [v.round().clamp(0.0, 1.0), 0.0, 1.0];
                Toggle
            }
            _ => {
                b.value = [v.round().clamp(0.0, 1.0), 0.0, 1.0];
                Choice(vec!["First".into(), "Second".into()])
            }
        };
    }
    match &mut b.kind {
        Toggle => {
            let mut enabled = b.value[0] == 1.0;
            if ui.checkbox(&mut enabled, "On by default").changed() {
                b.value[0] = if enabled { 1.0 } else { 0.0 };
                changed = true;
            }
        }
        Choice(names) => {
            ui.weak("Select a default and name each option.");
            for (i, name) in names.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    changed |= ui.radio_value(&mut b.value[0], i as f32, i.to_string()).changed();
                    changed |= ui.text_edit_singleline(name).changed();
                });
            }
            ui.horizontal(|ui| {
                if names.len() < 8 && ui.button("Add option").clicked() {
                    names.push(format!("Option {}", names.len() + 1));
                    changed = true;
                }
                if names.len() > 2 && ui.button("Remove last").clicked() {
                    names.pop();
                    changed = true;
                }
            });
            b.value[2] = (names.len() - 1) as f32;
            b.value[0] = b.value[0].min(b.value[2]);
        }
        _ => {}
    }
    changed
}
