//! Inspect the existing Formation texture without rerunning the simulation.
use eframe::egui::{self, Color32, Key, Rect, TextureHandle, Ui, pos2, vec2};

#[derive(Clone, Copy)]
struct Camera {
    center: egui::Pos2,
    zoom: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self { center: pos2(0.5, 0.5), zoom: 1. }
    }
}

impl Camera {
    fn frame(&mut self, delta: egui::Vec2) -> Rect {
        let size = self.zoom.recip();
        let half = size * 0.5;
        self.center += delta * size;
        self.center.x = self.center.x.clamp(half, 1. - half);
        self.center.y = self.center.y.clamp(half, 1. - half);
        Rect::from_center_size(self.center, vec2(size, size))
    }
}

pub(super) fn inspect(ui: &mut Ui, texture: &TextureHandle) {
    let id = ui.make_persistent_id("formation view");
    let mut camera = ui.data(|d| d.get_temp::<Camera>(id)).unwrap_or_default();
    ui.horizontal_wrapped(|ui| {
        if ui.button("Fit").clicked() {
            camera = Camera::default();
        }
        ui.add(egui::Slider::new(&mut camera.zoom, 1.0..=4.).suffix("×").text("View zoom"));
    });
    let side = ui.available_width().clamp(1., 384.);
    let (rect, response) = ui.allocate_exact_size(vec2(side, side), egui::Sense::click_and_drag());
    if response.double_clicked() {
        camera = Camera::default();
    }
    if response.clicked() || response.drag_started() {
        response.request_focus();
    }
    let mut delta = egui::Vec2::ZERO;
    if response.dragged() {
        delta -= response.drag_delta() / side;
    }
    if response.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(response.id, egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() })
        });
        delta += ui.input(|i| {
            let presses = |key| i.num_presses(key) as f32;
            vec2(presses(Key::ArrowRight) - presses(Key::ArrowLeft), presses(Key::ArrowDown) - presses(Key::ArrowUp)) * 0.06
        });
    }
    let uv = camera.frame(delta);
    ui.painter().image(texture.id(), rect, uv, Color32::WHITE);
    if response.has_focus() {
        ui.painter().rect_stroke(rect, 0, ui.visuals().selection.stroke, egui::StrokeKind::Inside);
    }
    response.on_hover_text("Drag or use the arrow keys to pan. Double-click to fit. This magnifies the preview only.");
    ui.data_mut(|d| d.insert_temp(id, camera));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zoom_keeps_the_texture_in_bounds_and_fit_restores_the_full_view() {
        let mut camera = Camera { zoom: 4., ..Default::default() };
        let rect = camera.frame(vec2(-8., 8.));
        assert_eq!(rect.min, pos2(0., 0.75));
        assert_eq!(rect.max, pos2(0.25, 1.));
        camera.zoom = 1.;
        assert_eq!(camera.frame(vec2(0.1, 0.2)), Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)));
    }
}
