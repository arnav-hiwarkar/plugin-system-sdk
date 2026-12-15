use craft_plugin_review::{Block, ColorControl, SampledCurve, reference::Reference};
use eframe::egui::{self, Ui, pos2, vec2};
use rfd::FileDialog;

pub struct Pad {
    op: Reference,
    values: Vec<[f32; 3]>,
    names: Vec<String>,
    shift: f32,
    amount: f32,
    selected: usize,
    channel: usize,
    fresh: bool,
    replace: bool,
    message: Option<String>,
}

fn axes(op: Reference) -> (&'static str, [&'static str; 3]) {
    use Reference::*;
    match op {
        Grade | Portrait | Mend => ("Source brightness", ["Red", "Green", "Blue"]),
        Timing => ("Selection order", ["Offset or ease in", "Ease out", "Unused"]),
        Motion => ("Local layer progress", ["X progress", "Y progress", "Opacity"]),
        Formation => ("Object index", ["X", "Y", "Depth"]),
        Beacon => ("Layer time", ["X", "Y", "Light level"]),
        Drift => ("Layer time", ["Simulation time", "Size", "Intensity"]),
        Dialogue => ("Clip time", ["Mic A weight", "Mic B weight", "Vote gate"]),
        Pulse => ("Trim time", ["Lift", "Reduction", "Correction gate"]),
    }
}

impl Pad {
    pub fn open(op: Reference, blocks: &[Block]) -> Self {
        let existing = SampledCurve::from_blocks(op, blocks);
        let fresh = existing.is_none();
        let (values, shift, amount) = if let Some((curve, shift, amount)) = existing {
            (curve.values().to_vec(), shift, amount)
        } else {
            let values = (0..5)
                .map(|i| {
                    let u = i as f32 / 4.0;
                    match op {
                        Reference::Dialogue | Reference::Pulse => [1.0; 3],
                        Reference::Beacon => [u, 0.5, 1.0],
                        Reference::Drift => [u, 1.0, 1.0],
                        Reference::Formation => [u, 0.5, 0.5],
                        _ => [u; 3],
                    }
                })
                .collect();
            (values, 0.0, 1.0)
        };
        let names = if fresh { Vec::new() } else { blocks.iter().map(|b| b.name.clone()).collect() };
        Self { op, values, names, shift, amount, selected: 0, channel: 0, fresh, replace: fresh && !blocks.is_empty(), message: None }
    }

    pub fn replaces_program(&self) -> bool {
        self.replace
    }

    pub fn blocks(&self) -> Result<Vec<Block>, String> {
        let mut blocks = SampledCurve::new(self.values.clone())?.blocks(self.op, self.shift, self.amount)?;
        if blocks.len() == self.names.len() {
            for (b, name) in blocks.iter_mut().zip(&self.names) {
                b.name.clone_from(name);
            }
        }
        Ok(blocks)
    }

    fn save(&self) -> Result<Option<String>, String> {
        let Some(path) = FileDialog::new().set_file_name("samples.json").save_file() else {
            return Ok(None);
        };
        let bytes = SampledCurve::new(self.values.clone())?.source()?;
        craft_ext::publish(&path, &bytes, false).map_err(|e| e.to_string())?;
        Ok(Some(format!("Saved the unshifted points to {}", path.display())))
    }

    pub fn show(&mut self, ui: &mut Ui) -> bool {
        let (input, channels) = axes(self.op);
        let mut changed = std::mem::take(&mut self.fresh);
        ui.heading("Sample curve");
        if self.replace {
            ui.weak("Keep program replaces the current program, its controls and variations. Cancel restores them.");
        }
        ui.label(format!("{input} runs left to right. Drag across the graph to set points on the active channel."));
        if matches!(self.op, Reference::Dialogue | Reference::Pulse) {
            ui.weak("Gate values below 0.5 switch off the vote or correction.");
        }
        ui.horizontal_wrapped(|ui| {
            for (i, label) in channels.iter().enumerate() {
                ui.selectable_value(&mut self.channel, i, *label);
            }
        });
        changed |= self.graph(ui);
        let n = self.values.len();
        ui.horizontal_wrapped(|ui| {
            let mut count = n;
            egui::ComboBox::from_id_salt("sample_count").selected_text(format!("{n} samples")).show_ui(ui, |ui| {
                for size in 2..=SampledCurve::MAX_POINTS {
                    ui.selectable_value(&mut count, size, size.to_string());
                }
            });
            if count != n {
                match SampledCurve::new(self.values.clone()).and_then(|c| c.resampled(count)) {
                    Ok(c) => {
                        self.values = c.values().to_vec();
                        self.selected = (self.selected * (count - 1) + (n - 1) / 2) / (n - 1);
                        changed = true;
                    }
                    Err(e) => self.message = Some(e),
                }
            }
            if ui.button("Reverse").clicked() {
                self.values.reverse();
                self.selected = self.values.len() - 1 - self.selected;
                changed = true;
            }
        });
        ui.weak("Changing the count resamples all channels and can soften peaks.");
        let mut number = self.selected + 1;
        ui.add(egui::Slider::new(&mut number, 1..=self.values.len()).text("Point"));
        self.selected = number - 1;
        let value = &mut self.values[self.selected];
        if matches!(self.op, Reference::Grade | Reference::Mend | Reference::Portrait) {
            changed |= ColorControl::edit(value, |rgb| ui.color_edit_button_srgb(rgb).changed());
        }
        for (v, label) in value.iter_mut().zip(channels) {
            changed |= ui.add(egui::Slider::new(v, 0.0..=1.0).text(label)).changed();
        }
        ui.separator();
        changed |= ui.add(egui::Slider::new(&mut self.shift, -1.0..=1.0).text("Curve shift")).changed();
        changed |= ui.add(egui::Slider::new(&mut self.amount, 0.0..=1.0).text("Curve amount")).changed();
        if changed {
            self.message = None;
        }
        if ui.button("Save points…").on_hover_text("Save the points alone for another operation. Shift and amount stay in the recipe.").clicked() {
            self.message = self.save().unwrap_or_else(Some);
        }
        if let Some(message) = &self.message {
            ui.label(message);
        }
        changed
    }

    fn graph(&mut self, ui: &mut Ui) -> bool {
        let (bounds, response) = ui.allocate_exact_size(vec2(ui.available_width(), 175.0), egui::Sense::click_and_drag());
        let r = bounds.shrink(10.0);
        if r.width() <= 0.0 {
            return false;
        }
        let last = self.values.len() - 1;
        let mut changed = false;
        if (response.clicked() || response.dragged() || response.drag_stopped())
            && let Some(pos) = response.interact_pointer_pos()
        {
            let index = (((pos.x - r.left()) / r.width()).clamp(0.0, 1.0) * last as f32).round() as usize;
            let value = ((r.bottom() - pos.y) / r.height()).clamp(0.0, 1.0);
            let from = if (response.dragged() || response.drag_stopped()) && !response.drag_started() && !response.clicked() {
                self.selected
            } else {
                index
            };
            let start = self.values[from][self.channel];
            let distance = index.abs_diff(from);
            for i in from.min(index)..=from.max(index) {
                let v = if i == index { value } else { (start + (value - start) * i.abs_diff(from) as f32 / distance as f32).clamp(0.0, 1.0) };
                changed |= self.values[i][self.channel] != v;
                self.values[i][self.channel] = v;
            }
            self.selected = index;
        }
        let painter = ui.painter_at(bounds);
        painter.rect_filled(bounds, 5.0, ui.visuals().extreme_bg_color);
        let x = |i: usize| r.left() + r.width() * i as f32 / last as f32;
        let point = |i: usize, c: usize| pos2(x(i), r.bottom() - self.values[i][c] * r.height());
        let grid = ui.visuals().widgets.noninteractive.bg_stroke;
        for i in 0..=last {
            painter.vline(x(i), r.y_range(), grid);
        }
        painter.hline(r.x_range(), r.center().y, grid);
        for offset in [1, 2, 0] {
            let c = (self.channel + offset) % 3;
            let stroke = if offset == 0 {
                egui::Stroke::new(2.5, ui.visuals().selection.stroke.color)
            } else {
                egui::Stroke::new(1.0, ui.visuals().weak_text_color())
            };
            for i in 0..last {
                painter.line_segment([point(i, c), point(i + 1, c)], stroke);
            }
            if offset == 0 {
                for i in 0..=last {
                    painter.circle_filled(point(i, c), if i == self.selected { 5.5 } else { 3.0 }, stroke.color);
                }
            }
        }
        changed
    }
}
