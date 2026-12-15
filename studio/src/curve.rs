use craft_plugin_review::{Block, ColorControl, Cubic, reference::Reference};
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};

const HANDLES: [&str; 4] = ["Start", "Handle 1", "Handle 2", "End"];

pub struct Pad {
    pub curve: Cubic,
    operation: Reference,
    selected: usize,
    channel: usize,
    fresh: bool,
    replace: bool,
}

impl Pad {
    pub fn open(operation: Reference, blocks: &[Block]) -> Result<Self, String> {
        let existing = Cubic::from_blocks(operation, blocks);
        let curve = existing.or_else(|| Cubic::starter(operation)).ok_or("This adapter has no cubic input.")?;
        Ok(Self { curve, operation, selected: 0, channel: 0, fresh: existing.is_none(), replace: existing.is_none() && !blocks.is_empty() })
    }

    pub fn show(&mut self, ui: &mut Ui, time: f32) -> bool {
        let palette = Cubic::palette(self.operation);
        let xy = matches!(self.operation, Reference::Formation | Reference::Beacon);
        let channels = match self.operation {
            Reference::Formation => ["X", "Y", "Depth"],
            Reference::Beacon => ["X", "Y", "Brightness"],
            Reference::Drift => ["Time", "Size", "Intensity"],
            _ => ["Red", "Green", "Blue"],
        };
        ui.heading(if palette {
            "Palette curve"
        } else if xy {
            "Motion path"
        } else {
            "Particle curves"
        });
        if self.replace {
            ui.weak("Keep program replaces the existing program and its controls. Cancel restores the original.");
        }
        ui.label(if palette {
            "Drag a handle to change the selected channel. The gradient runs from dark to bright inputs."
        } else if xy {
            "Drag a point to shape the path. The inner handles steer the curve between the endpoints."
        } else {
            "Select a channel and drag its handles. The horizontal axis runs from the first frame to the last."
        });
        if !xy {
            ui.horizontal(|ui| {
                for (i, label) in channels.iter().enumerate() {
                    ui.selectable_value(&mut self.channel, i, *label);
                }
            });
        }
        let mut changed = std::mem::take(&mut self.fresh);
        changed |= self.draw(ui, xy, time);
        if palette {
            let (strip, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
            for i in 0..128 {
                let left = strip.left() + strip.width() * i as f32 / 128.0;
                let x = (i as f32 + 0.5) / 128.0;
                let [r, g, b] = self.curve.sample(x).map(|v| (v * 255.0).round() as u8);
                ui.painter().rect_filled(
                    Rect::from_min_size(pos2(left, strip.top()), vec2(strip.width() / 128.0 + 0.5, strip.height())),
                    0.0,
                    Color32::from_rgb(r, g, b),
                );
            }
        }
        ui.horizontal_wrapped(|ui| {
            let labels = if palette { ["Shadows", "Low mids", "High mids", "Highlights"] } else { HANDLES };
            for (i, label) in labels.iter().enumerate() {
                ui.selectable_value(&mut self.selected, i, *label);
            }
        });
        let value = &mut self.curve.points[self.selected];
        if palette {
            changed |= ColorControl::edit(value, |rgb| ui.color_edit_button_srgb(rgb).changed());
        }
        for (slot, label) in value.iter_mut().zip(channels) {
            changed |= ui.add(egui::Slider::new(slot, 0.0..=1.0).text(label)).changed();
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("Reverse").clicked() {
                self.curve.points.reverse();
                self.selected = 3 - self.selected;
                changed = true;
            }
            if ui.button("Straighten").clicked() {
                let [a, _, _, b] = self.curve.points;
                for i in 1..=2 {
                    self.curve.points[i] = std::array::from_fn(|c| a[c] + (b[c] - a[c]) * i as f32 / 3.0);
                }
                changed = true;
            }
            if ui.button("Reset curve").clicked()
                && let Some(default) = Cubic::starter(self.operation)
            {
                self.curve = default;
                changed = true;
            }
        });
        changed
    }

    fn draw(&mut self, ui: &mut Ui, xy: bool, time: f32) -> bool {
        let (bounds, response) = ui.allocate_exact_size(vec2(ui.available_width(), 212.0), Sense::click_and_drag());
        let r = bounds.shrink(12.0);
        if r.width() <= 0.0 {
            return false;
        }
        let painter = ui.painter_at(bounds);
        let active = ui.visuals().selection.stroke.color;
        let edge = ui.visuals().widgets.noninteractive.bg_stroke;
        painter.rect_filled(bounds, 5.0, ui.visuals().extreme_bg_color);
        for i in 0..=4 {
            let fraction = i as f32 / 4.0;
            let (x, y) = (r.left() + r.width() * fraction, r.top() + r.height() * fraction);
            painter.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], edge);
            painter.line_segment([pos2(r.left(), y), pos2(r.right(), y)], edge);
        }
        let project = |p: [f32; 3], t: f32, c: usize| -> Pos2 {
            let (x, y) = if xy { (p[0], p[1]) } else { (t, 1.0 - p[c]) };
            r.min + vec2(x * r.width(), y * r.height())
        };
        let channel = self.channel;
        let handle = |curve: Cubic, i: usize| project(curve.points[i], i as f32 / 3.0, channel);
        if response.drag_started() || response.clicked() {
            if let Some(pos) = ui.input(|i| i.pointer.press_origin()).or_else(|| response.interact_pointer_pos()) {
                let distance = |index: usize| handle(self.curve, index).distance_sq(pos);
                if let Some(nearest) = (0..4).min_by(|&a, &b| distance(a).total_cmp(&distance(b))) {
                    self.selected = nearest;
                }
            }
        }
        let mut changed = false;
        if response.dragged()
            && let Some(pos) = response.interact_pointer_pos()
        {
            let unit = (pos - r.min) / r.size();
            let p = &mut self.curve.points[self.selected];
            let old = *p;
            if xy {
                p[0] = unit.x.clamp(0.0, 1.0);
                p[1] = unit.y.clamp(0.0, 1.0);
            } else {
                p[channel] = (1.0 - unit.y).clamp(0.0, 1.0);
            }
            changed = *p != old;
        }
        for c in 0..if xy { 1 } else { 3 } {
            let stroke = if c == channel { Stroke::new(2.75, active) } else { Stroke::new(1.0, ui.visuals().weak_text_color()) };
            let line = (0..=80)
                .map(|i| {
                    let t = i as f32 / 80.0;
                    project(self.curve.sample(t), t, c)
                })
                .collect();
            painter.add(egui::Shape::line(line, stroke));
        }
        for i in [0, 2] {
            painter.line_segment([handle(self.curve, i), handle(self.curve, i + 1)], Stroke::new(1.0, ui.visuals().text_color()));
        }
        if matches!(self.operation, Reference::Beacon | Reference::Drift) {
            painter.circle_filled(project(self.curve.sample(time), time, channel), 4.5, ui.visuals().warn_fg_color);
        }
        for i in 0..4 {
            let center = handle(self.curve, i);
            let color = if i == self.selected { active } else { ui.visuals().text_color() };
            painter.circle_filled(center, if i == self.selected { 7.0 } else { 5.0 }, color);
            painter.circle_stroke(center, 8.0, Stroke::new(1.0, color));
        }
        changed
    }
}
