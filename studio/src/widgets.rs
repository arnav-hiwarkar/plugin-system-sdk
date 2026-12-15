use crate::sample::{Output, View};
use craft_plugin_lab::dialogue::{Angle, Cut, WINDOW};
use craft_plugin_review::{
    Settings,
    recipe::{Formation, Solid},
    reference::Reference,
};
use eframe::egui::{self, Color32, Rect, TextureHandle, Ui, pos2, vec2};

pub fn parameters(ui: &mut Ui, settings: &mut Settings, inputs: Option<craft_plugin_review::recipe::FieldInfo>) -> bool {
    let mut changed = false;
    macro_rules! slider {
        ($name:literal,$value:expr,$range:expr) => {
            changed |= ui.add(egui::Slider::new($value, $range).text($name)).changed()
        };
    }
    match settings {
        Settings::Pulse { radius, max_stops, cut, strength } => {
            slider!("Window radius", radius, 1..=12);
            slider!("Limit in stops", max_stops, 0.01..=1.5);
            slider!("Cut threshold", cut, 0.05..=2.0);
            slider!("Strength", strength, 0.0..=1.0);
        }
        Settings::Drift(p) => {
            slider!("Seed", &mut p.seed, 0..=65535);
            slider!("Particles", &mut p.count, 1..=2048);
            slider!("Flow speed", &mut p.speed, 0.0..=1.0);
            slider!("Drag", &mut p.drag, 0.0..=20.0);
            slider!("Seconds", &mut p.seconds, 0.0..=8.0);
            slider!("Radius px", &mut p.size, 0.0..=24.0);
            slider!("Intensity", &mut p.intensity, 0.0..=8.0);
            ui.horizontal(|ui| {
                changed |= ui.color_edit_button_rgb(&mut p.color).changed();
                ui.label("Particle tint");
            });
        }
        Settings::Formation(layout) => {
            egui::ComboBox::from_label("Shape").selected_text(format!("{:?}", layout.shape)).show_ui(ui, |ui| {
                for shape in Solid::ALL {
                    changed |= ui.selectable_value(&mut layout.shape, shape, format!("{shape:?}")).changed();
                }
            });
            slider!("Layers", &mut layout.count, 1..=Formation::LIMIT);
            slider!("Size", &mut layout.size, 0.005..=0.5);
            slider!("Spread", &mut layout.spread, 0.0..=1.0);
            slider!("Depth", &mut layout.depth, 0.0..=1.0);
            slider!("Twist °", &mut layout.twist, -720.0..=720.0);
            slider!("Metallic", &mut layout.metallic, 0.0..=1.0);
            slider!("Roughness", &mut layout.roughness, 0.0..=1.0);
            ui.horizontal(|ui| {
                changed |= ui.color_edit_button_rgb(&mut layout.start).changed();
                ui.label("First");
                changed |= ui.color_edit_button_rgb(&mut layout.end).changed();
                ui.label("Last");
            });
        }
        Settings::Grade { contrast, saturation, strength } => {
            slider!("Contrast", contrast, 0.0..=2.0);
            slider!("Saturation", saturation, 0.0..=2.0);
            slider!("Strength", strength, 0.0..=1.0);
        }
        Settings::Beacon { search, threshold, radius, intensity, color, streak, angle_degrees, ring } => {
            slider!("Search px", search, 0..=512);
            slider!("Threshold", threshold, 0.0..=16.0);
            slider!("Radius px", radius, 0.5..=512.0);
            slider!("Intensity", intensity, 0.0..=16.0);
            ui.horizontal(|ui| {
                changed |= ui.color_edit_button_rgb(color).changed();
                ui.label("Linear light color");
            });
            slider!("Streak", streak, 0.0..=1.0);
            slider!("Angle °", angle_degrees, -360.0..=360.0);
            slider!("Ring", ring, 0.0..=1.0);
        }
        Settings::Portrait { radius, detail_gain, tone_gain } => {
            if inputs.is_none_or(|info| info.reads_source || info.reads_mean) {
                slider!("Radius px", radius, 1..=8);
            }
            if inputs.is_none_or(|info| info.reads_source) {
                slider!("Detail", detail_gain, 0.0..=2.0);
                slider!("Tone", tone_gain, 0.0..=2.0);
            }
        }
        Settings::Dialogue { hold_windows, confirm_windows, margin_db } => {
            slider!("Hold", &mut *hold_windows, 5..=100);
            *confirm_windows = (*confirm_windows).min(*hold_windows);
            slider!("Confirm", confirm_windows, 1..=*hold_windows);
            slider!("Margin dB", margin_db, 0.0..=24.0);
            ui.weak("Each hold or confirmation window lasts 100 ms.");
        }
        Settings::Mend { reach, texture, strength } => {
            slider!("Donor reach px", reach, 1..=128);
            slider!("Texture", texture, 0.0..=1.0);
            slider!("Strength", strength, 0.0..=1.0);
        }
    }
    changed
}

pub fn sample_settings(ui: &mut Ui, view: &mut View, operation: Reference, brushes: &[String]) -> bool {
    let mut changed = false;
    if operation == Reference::Formation {
        changed |= ui.add(egui::Slider::new(&mut view.orbit, -180.0..=180.0).text("Orbit view °")).changed();
    }
    if matches!(operation, Reference::Beacon | Reference::Drift) {
        changed |= ui.add(egui::Slider::new(&mut view.time, 0..=64).text("Motion sample")).changed();
    }
    if operation == Reference::Portrait {
        changed |= ui.checkbox(&mut view.paint, "Limit sample to a brush stroke").changed();
    }
    if operation == Reference::Beacon && !brushes.is_empty() {
        changed |= ui.checkbox(&mut view.paint, "Paint a light holdout").changed();
    }
    if operation == Reference::Mend || (view.paint && !brushes.is_empty()) {
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_label("Brush").selected_text(brushes.get(view.brush).map(String::as_str).unwrap_or("Select")).show_ui(ui, |ui| {
                for (i, name) in brushes.iter().enumerate() {
                    changed |= ui.selectable_value(&mut view.brush, i, name.as_str()).changed();
                }
            });
            changed |= ui.add(egui::Slider::new(&mut view.pressure, 0.0..=1.0).text("Pressure")).changed();
        });
    }
    changed
}

pub fn guide(ui: &mut Ui, operation: Reference) {
    ui.label(match operation {
        Reference::Pulse => "Source is brightness, relative correction size and time. Return lift weight, lowering weight and a gate.",
        Reference::Drift => "Source repeats time. Return age, size and intensity multipliers.",
        Reference::Formation => "Source repeats the instance fraction. Return normalized x, y and depth.",
        Reference::Grade => "Source is RGB after saturation, contrast and any embedded look. Output supplies table RGB.",
        Reference::Portrait => "Source is RGB after retouch. Position gives centered x and y coordinates and zero depth.",
        Reference::Beacon => "Source repeats time from 0 to 1. Return x, y and brightness.",
        Reference::Dialogue => "Source is left RMS, right RMS and time. Return two votes and a switch gate.",
        Reference::Mend => "Source is donor RGB. Return the repair color. Brush and selection set opacity.",
    });
    ui.monospace("input = source\ngain = slider 0.8 0 1 Gain\nresult = mul input gain");
    ui.weak("Use a name once. The last assignment is the result. Up to 32 lines and eight controls.");
    ui.label(
        "value · vector · color · slider · source · abs · sqrt · normalize · sin · add · sub · mul · div · min · max · step · dot · cross · mix",
    );
    ui.label("API 1.9 · x · y · z · join · length · cos · floor · fract · hash · rotate · smooth");
    ui.label("API 1.13 · distance · box · segment · diffuse · reflect · spin · noise");
    if operation == Reference::Portrait {
        ui.label("API 1.16 · original · mean · detail · slope · coverage");
        ui.label("API 1.18 · offset delta · sample selected RGB at a signed displacement in pixels, right and up, limited to 64 on each axis.");
    } else if operation == Reference::Pulse {
        ui.label("API 1.19 · meter reads average linear RGB. Tones reads dark share, bright share and normalized range. Shot reads shot progress and first and last frame flags.");
        ui.label("API 1.15 · outputs weights color tone · color sets temperature, tint and saturation. Tone sets contrast, highlights and shadows. Neutral is 0.5.");
    } else if matches!(operation, Reference::Beacon | Reference::Formation) {
        ui.label("API 1.14 · outputs path tint shape · add appearance in Edit blocks.");
    }
}

pub enum Display {
    Exposure { values: Vec<f32>, curve: craft_plugin_lab::pulse::Curve },
    Scene(TextureHandle),
    Images { before: TextureHandle, after: TextureHandle, caption: String },
    Timeline { levels: Vec<[f32; 2]>, cuts: Vec<Cut> },
}

impl Display {
    pub fn load(ctx: &egui::Context, output: Output) -> Self {
        match output {
            Output::Exposure { values, curve } => Self::Exposure { values, curve },
            Output::Scene(bytes) => {
                let image = egui::ColorImage::from_rgb([256, 256], &bytes);
                Self::Scene(ctx.load_texture("Formation", image, egui::TextureOptions::LINEAR))
            }
            Output::Picture { size, before, after, caption } => {
                let texture = |name: &str, bytes: &[u8]| {
                    ctx.load_texture(name, egui::ColorImage::from_rgba_unmultiplied(size, bytes), egui::TextureOptions::LINEAR)
                };
                Self::Images { before: texture("input", &before), after: texture("output", &after), caption }
            }
            Output::Shots { levels, cuts } => Self::Timeline { levels, cuts },
        }
    }

    pub fn show(&self, ui: &mut Ui, split: &mut f32) {
        match self {
            Self::Exposure { values, curve } => {
                let stops = &curve.stops;
                let boundaries = &curve.boundaries;
                let (area, hover) = ui.allocate_exact_size(vec2(ui.available_width().max(1.0), 200.0), egui::Sense::hover());
                let x = |i: usize| area.left() + area.width() * i as f32 / (values.len() - 1) as f32;
                let point = |i: usize, delta: f32| pos2(x(i), area.top() + area.height() * ((-values[i] - delta - 1.0) / 6.0).clamp(0.0, 1.0));
                let ink = ui.visuals().text_color();
                for i in 1..values.len() {
                    if boundaries.contains(&i) {
                        ui.painter().vline(x(i), area.y_range(), (1.0, ink));
                    } else {
                        ui.painter().line_segment([point(i - 1, 0.0), point(i, 0.0)], (1.0, ink.gamma_multiply(0.48)));
                        ui.painter().line_segment([point(i - 1, stops[i - 1]), point(i, stops[i])], (2.5, Color32::from_rgb(25, 165, 164)));
                    }
                }
                if let Some(p) = hover.hover_pos() {
                    let i = (((p.x - area.left()) / area.width()).clamp(0.0, 1.0) * (values.len() - 1) as f32).round() as usize;
                    ui.painter().circle_filled(point(i, stops[i]), 3.0, ui.visuals().selection.stroke.color);
                    let mut note = format!("Frame {} · {:+.3} EV", i + 1, stops[i]);
                    if let Some(meter) = curve.meter_summary(i) {
                        note.push('\n');
                        note.push_str(&meter);
                    }
                    hover.on_hover_text(note);
                }
                if curve.signals(0).is_some() {
                    ui.label("120 frames · warm and cool shots · hover for measurements");
                } else {
                    ui.label("120 frames · two shots with a fade and flicker");
                }
                ui.small("Thin line shows measured light. Teal shows the correction. Vertical lines mark detected cuts.");
                for (channel, track) in curve.tracks().skip(1) {
                    ui.horizontal(|ui| {
                        ui.add_sized([104.0, 32.0], egui::Label::new(channel.label()));
                        let (rect, hover) = ui.allocate_exact_size(vec2(ui.available_width().max(1.0), 32.0), egui::Sense::hover());
                        let y = rect.center().y;
                        let step = rect.width() / track.len() as f32;
                        ui.painter().hline(rect.x_range(), y, (1.0, ink.gamma_multiply(0.3)));
                        let point = |i: usize| pos2(rect.left() + (i as f32 + 0.5) * step, y - (track[i] - channel.neutral()) * 0.15);
                        for i in 1..track.len() {
                            ui.painter().line_segment([point(i - 1), point(i)], (1.5, ink));
                        }
                        if let Some(pos) = hover.hover_pos() {
                            let i = (((pos.x - rect.left()) / step) as usize).min(track.len() - 1);
                            ui.painter().circle_filled(point(i), 3.0, ui.visuals().selection.stroke.color);
                            hover.on_hover_text(format!("Frame {} · {} {:.2}", i + 1, channel.label(), track[i]));
                        }
                    });
                }
            }
            Self::Scene(texture) => {
                let side = ui.available_width().min(384.0);
                ui.add(egui::Image::from_texture(texture).fit_to_exact_size(vec2(side, side)));
                ui.small("Faceted layout preview. Check materials, lighting and the active camera in EffectCraft.");
            }
            Self::Images { before, after, caption } => {
                let [width, height] = before.size();
                let ratio = height as f32 / width as f32;
                let w = ui.available_width().min(700.0).min(460.0 / ratio);
                let (rect, drag) = ui.allocate_exact_size(vec2(w, w * ratio), egui::Sense::click_and_drag());
                if let Some(p) = drag.interact_pointer_pos() {
                    *split = ((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
                }
                let x = rect.left() + rect.width() * *split;
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                ui.painter().image(after.id(), rect, uv, Color32::WHITE);
                if *split > 0.0 {
                    let left = Rect::from_min_max(rect.min, pos2(x, rect.bottom()));
                    ui.painter().with_clip_rect(left.intersect(ui.clip_rect())).image(before.id(), rect, uv, Color32::WHITE);
                    ui.painter().vline(x, rect.y_range(), (1.5, Color32::WHITE));
                }
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Before").clicked() {
                        *split = 1.0;
                    }
                    if ui.button("Split").clicked() {
                        *split = 0.5;
                    }
                    if ui.button("After").clicked() {
                        *split = 0.0;
                    }
                    ui.weak("Drag the divider");
                });
                ui.small(caption.as_str());
            }
            Self::Timeline { levels, cuts } => timeline(ui, levels, cuts),
        }
    }
}

fn timeline(ui: &mut Ui, levels: &[[f32; 2]], cuts: &[Cut]) {
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 185.0), egui::Sense::hover());
    let ink = [Color32::from_rgb(41, 165, 179), Color32::from_rgb(233, 152, 83)];
    let x = |i: usize| area.left() + area.width() * i as f32 / levels.len() as f32;
    for (i, pair) in levels.iter().enumerate() {
        for (ch, value) in pair.iter().enumerate() {
            let y = area.top() + 58.0 + ch as f32 * 62.0;
            ui.painter().rect_filled(Rect::from_min_max(pos2(x(i), y - 55.0 * value.sqrt()), pos2(x(i + 1), y)), 0, ink[ch]);
        }
    }
    for (index, cut) in cuts.iter().enumerate() {
        let end = cuts.get(index + 1).map_or(levels.len(), |next| next.sample / WINDOW);
        let ch = usize::from(cut.angle == Angle::Right);
        let rect = Rect::from_min_max(pos2(x(cut.sample / WINDOW), area.bottom() - 44.0), pos2(x(end), area.bottom() - 16.0));
        ui.painter().rect_filled(rect, 2, ink[ch]);
        if rect.width() > 10.0 {
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, ["A", "B"][ch], egui::FontId::proportional(12.0), Color32::BLACK);
        }
    }
    ui.label(format!("Microphones A and B · {:.1} seconds · {} shots", levels.len() as f32 / 10.0, cuts.len()));
    ui.horizontal_wrapped(|ui| {
        for cut in cuts {
            let angle = if cut.angle == Angle::Left { "A" } else { "B" };
            ui.monospace(format!("{:.1}s {angle}", cut.sample as f32 / 48000.0));
        }
    });
}
