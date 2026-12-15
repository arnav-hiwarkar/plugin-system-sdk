use craft_plugin_review::{Block, Draft, Op, reference::Reference};
use eframe::egui::{self, Ui};

pub enum Action {
    Stay,
    Preview(Draft),
    Accept,
    Cancel,
}

pub struct Workspace {
    pub original: Draft,
    pub source: Vec<u8>,
    blocks: Vec<Block>,
    pad: Option<crate::curve::Pad>,
    selected: usize,
    dirty: bool,
    error: Option<String>,
}

impl Workspace {
    pub fn open(draft: &Draft) -> Result<Self, String> {
        let blocks = draft.blocks()?;
        Ok(Self {
            original: draft.clone(),
            source: draft.source()?,
            pad: None,
            selected: blocks.len().saturating_sub(1),
            blocks,
            dirty: false,
            error: None,
        })
    }

    pub fn curve(draft: &Draft) -> Result<Self, String> {
        let mut workspace = Self::open(draft)?;
        workspace.pad = Some(crate::curve::Pad::open(draft.settings.operation(), &workspace.blocks)?);
        Ok(workspace)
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
        self.blocks.get(left + 1).is_some_and(|right| !right.inputs[..right.op.ports().len()].contains(&(left as u8)))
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

    fn list(&mut self, ui: &mut Ui) {
        ui.label(format!("{} of {} blocks · last block is the output", self.blocks.len(), Block::LIMIT));
        if self.blocks.is_empty() {
            ui.weak("There is no custom program. Add the adapter input to start.");
            return;
        }
        egui::ScrollArea::vertical().id_salt("block-list").max_height(225.0).show(ui, |ui| {
            for (index, b) in self.blocks.iter().enumerate() {
                let mut row = format!("{:02}   {}   ·   {}", index + 1, b.name, b.op.name());
                for (i, &r) in b.inputs[..b.op.ports().len()].iter().enumerate() {
                    row.push_str(if i == 0 { "  " } else { ", " });
                    row.push_str(&self.blocks[usize::from(r)].name);
                }
                if index + 1 == self.blocks.len() {
                    row.push_str("  → output");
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
        let used = self.blocks.iter().any(|b| b.inputs[..b.op.ports().len()].contains(&(self.selected as u8)));
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(end < Block::LIMIT, |ui| {
                if ui.button("Add block").clicked() {
                    self.insert(end, if end == 0 { Op::Source } else { Op::Abs });
                    changed = true;
                } else if ui.add_enabled(end > 0, egui::Button::new("Insert before")).clicked() {
                    self.insert(self.selected, Op::Value);
                    changed = true;
                } else if ui.add_enabled(end > 0, egui::Button::new("Add slider")).clicked() {
                    self.insert(end, Op::Slider);
                    changed = true;
                } else if ui
                    .add_enabled(end >= 3 && self.blocks.first().is_some_and(|b| b.op == Op::Source), egui::Button::new("Blend with input"))
                    .on_hover_text("Mix the first block and the previous result using the last block as the amount.")
                    .clicked()
                {
                    self.insert(end, Op::Mix);
                    changed = true;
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

    fn edit_list(&mut self, ui: &mut Ui) -> bool {
        ui.heading("Program blocks");
        ui.weak("Keep program saves one undoable draft edit. Cancel restores the previous program.");
        self.list(ui);
        let mut changed = self.tools(ui);
        if !self.blocks.is_empty() {
            let (prior, tail) = self.blocks.split_at_mut(self.selected);
            let position = self.original.settings.operation() == Reference::Portrait;
            ui.separator();
            changed |= ui.push_id(("block", self.selected), |ui| properties(ui, prior, &mut tail[0], position)).inner;
        }
        changed
    }

    pub fn show(&mut self, ui: &mut Ui, time: f32) -> Action {
        let changed = if let Some(pad) = &mut self.pad {
            let changed = pad.show(ui, time);
            let to_blocks = ui.button("Continue in blocks").clicked();
            if changed {
                match pad.curve.blocks(self.original.settings.operation()) {
                    Ok(blocks) => {
                        self.selected = blocks.len().saturating_sub(1);
                        self.blocks = blocks;
                    }
                    Err(e) => {
                        self.error = Some(e);
                        return Action::Stay;
                    }
                }
            }
            if to_blocks {
                self.pad = None;
            }
            changed
        } else {
            self.edit_list(ui)
        };
        if changed {
            self.dirty = true;
            match self.original.with_blocks(&self.blocks) {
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
            if ui.add_enabled(self.dirty && self.error.is_none(), egui::Button::new("Keep program")).clicked() {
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

fn properties(ui: &mut Ui, prior: &[Block], b: &mut Block, position: bool) -> bool {
    let mut changed = false;
    let old = b.op;
    ui.horizontal_wrapped(|ui| {
        ui.label("Name");
        changed |= ui.add(egui::TextEdit::singleline(&mut b.name).char_limit(32).desired_width(140.0)).changed();
        egui::ComboBox::from_id_salt("operator").selected_text(b.op.name()).show_ui(ui, |ui| {
            for &op in Op::ALL {
                if (op == Op::Position && !position) || (prior.is_empty() && !op.ports().is_empty()) {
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
    for (i, label) in b.op.ports().iter().enumerate() {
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
        Op::Slider => &["Default", "Min", "Max"],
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
                changed |= ui.add(egui::DragValue::new(v).range(limit.clone()).speed(0.01)).changed();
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
