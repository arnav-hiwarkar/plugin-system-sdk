use craft_plugin_lab::pulse::Curve;
use eframe::egui::{self, Color32, Rect, Ui, pos2, vec2};

pub struct Graph {
    curve: Curve,
    values: Vec<f32>,
    low: f32,
    high: f32,
    local: bool,
}

impl Graph {
    pub fn new(values: Vec<f32>, curve: Curve, local: bool) -> Self {
        let (mut low, mut high) = (f32::INFINITY, f32::NEG_INFINITY);
        for (&v, &delta) in values.iter().zip(&curve.stops) {
            low = low.min(v).min(v + delta);
            high = high.max(v).max(v + delta);
        }
        let margin = ((high - low) * 0.06).max(0.125);
        Self { curve, values, low: low - margin, high: high + margin, local }
    }

    pub fn show(&self, ui: &mut Ui, held: &mut usize) {
        let count = self.values.len();
        let cuts = &self.curve.boundaries;
        *held = (*held).clamp(1, count);
        let origin = if self.local {
            "Local sequence"
        } else if self.curve.signals(0).is_some() {
            "Warm and cool sample"
        } else {
            "Fade and flicker sample"
        };
        ui.label(format!("{origin} · {count} frames · {} shots", cuts.len() + 1));
        ui.horizontal_wrapped(|ui| {
            if ui.button("Previous shot").clicked() {
                *held = cuts.iter().rev().find(|&&i| i + 1 < *held).map_or(1, |&i| i + 1);
            }
            if ui.add_enabled(cuts.last().is_some_and(|&i| i >= *held), egui::Button::new("Next shot")).clicked()
                && let Some(&next) = cuts.iter().find(|&&i| i >= *held)
            {
                *held = next + 1;
            }
            ui.add(egui::Slider::new(&mut *held, 1..=count).text("Frame"));
        });
        let colors = self.curve.tracks().skip(1).count();
        let (area, drag) = ui.allocate_exact_size(vec2(ui.available_width().max(1.0), 172.0 + 32.0 * colors as f32), egui::Sense::click_and_drag());
        let left = area.left() + (area.width() * 0.36).min(98.0);
        let step = (area.right() - left) / count as f32;
        let x = |i: usize| left + (i as f32 + 0.5) * step;
        let index = |v: f32| (((v - left) / step.max(0.001)) as usize).min(count - 1);
        if let Some(p) = drag.interact_pointer_pos() {
            *held = index(p.x) + 1;
        }
        let frame = drag.hover_pos().filter(|p| p.x >= left).map_or(*held - 1, |p| index(p.x));
        let painter = ui.painter_at(area);
        let ink = ui.visuals().text_color();
        let accent = ui.visuals().selection.stroke.color;
        let label = |y: f32, text: &str| {
            painter.text(pos2(area.left(), y), egui::Align2::LEFT_CENTER, text, egui::TextStyle::Small.resolve(ui.style()), ink);
        };
        let exposure = Rect::from_min_max(pos2(left, area.top()), pos2(area.right(), area.top() + 166.0));
        let y = |v: f32| exposure.bottom() - exposure.height() * (v - self.low) / (self.high - self.low);
        let point = |i: usize, delta: f32| pos2(x(i), y(self.values[i] + delta));
        let line = Color32::from_rgb(25, 165, 164);
        label(exposure.top() + 9.0, &format!("{:+.2} EV", self.high));
        label(exposure.center().y, "Exposure");
        label(exposure.bottom() - 9.0, &format!("{:+.2} EV", self.low));
        for &cut in cuts {
            painter.vline(left + cut as f32 * step, area.y_range(), (1.0, ink.gamma_multiply(0.35)));
        }
        for (start, end) in std::iter::once(0).chain(cuts.iter().copied()).zip(cuts.iter().copied().chain([count])) {
            if end == start + 1 {
                painter.circle_filled(point(start, 0.0), 2.0, line);
            }
            for i in start + 1..end {
                painter.line_segment([point(i - 1, 0.0), point(i, 0.0)], (1.0, ink.gamma_multiply(0.6)));
                painter.line_segment([point(i - 1, self.curve.stops[i - 1]), point(i, self.curve.stops[i])], (2.25, line));
            }
        }
        painter.vline(x(frame), area.y_range(), (1.0, accent));
        painter.circle_filled(point(frame, self.curve.stops[frame]), 3.5, accent);
        for (row, (channel, track)) in self.curve.tracks().skip(1).enumerate() {
            let base = area.top() + 188.0 + row as f32 * 32.0;
            label(base - 6.0, channel.label());
            label(base + 6.0, &format!("{:.2}", track[frame]));
            painter.hline(left..=area.right(), base, (1.0, ink.gamma_multiply(0.3)));
            let point = |i: usize| pos2(x(i), base - (track[i] - channel.neutral()) * 0.14);
            for i in 1..count {
                painter.line_segment([point(i - 1), point(i)], (1.5, ink));
            }
            painter.circle_filled(point(frame), 3.0, accent);
        }
        let v = self.values[frame];
        let delta = self.curve.stops[frame];
        ui.label(format!("Frame {} · {v:+.3} EV to {:+.3} EV · change {delta:+.3}", frame + 1, v + delta));
        if let Some(meter) = self.curve.meter_summary(frame) {
            ui.label(meter);
        }
        ui.small("Thin line shows measured light. Teal shows the correction. Click to hold a frame or hover to compare tracks.");
    }
}
