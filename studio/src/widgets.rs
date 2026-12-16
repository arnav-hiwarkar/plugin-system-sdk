mod exposure;

use crate::sample::{Output, View};
use craft_plugin_lab::dialogue::{Angle, Cut, Region, RegionKind, WINDOW};
use craft_plugin_review::{
    Settings,
    recipe::{Drift, Formation, Solid},
    reference::Reference,
};
use eframe::egui::{self, Color32, Rect, TextureHandle, Ui, pos2, vec2};

pub fn parameters(ui: &mut Ui, settings: &mut Settings, inputs: Option<craft_plugin_review::recipe::FieldInfo>, simulation: bool) -> bool {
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
        Settings::Timing(t) => {
            use craft_plugin_review::recipe::{Timing, TimingMode};
            egui::ComboBox::from_label("Timeline edit").selected_text(t.mode.label()).show_ui(ui, |ui| {
                for mode in TimingMode::ALL {
                    if ui.selectable_value(&mut t.mode, mode, mode.label()).changed() {
                        changed = true;
                        if !mode.uses_frames() {
                            t.frames = 0;
                        } else if t.frames == 0 {
                            t.frames = 12;
                        }
                        if matches!(mode, TimingMode::TrimIn | TimingMode::TrimOut) {
                            t.frames = t.frames.max(0);
                        }
                        if mode.transfer() {
                            t.reverse = false;
                        }
                    }
                }
            });
            ui.weak(t.mode.permission());
            if t.mode.uses_frames() {
                let min = if matches!(t.mode, TimingMode::TrimIn | TimingMode::TrimOut) { 0 } else { -Timing::FRAMES };
                slider!("Frame limit", &mut t.frames, min..=Timing::FRAMES);
            }
            if !t.mode.transfer() {
                changed |= ui.checkbox(&mut t.reverse, "Reverse selection order").changed();
            } else if inputs.is_some() {
                ui.weak("Remove the program to transfer the first selected key directly.");
            }
        }
        Settings::Motion(p) => {
            changed |= ui.add_enabled(!simulation, egui::Checkbox::new(&mut p.text_only, "Text layers only")).changed();
            changed |= ui.checkbox(&mut p.fade, "Write opacity").changed();
            slider!("Layer stagger", &mut p.stagger, 0.0..=0.9);
            slider!("Horizontal travel", &mut p.travel[0], -2.0..=2.0);
            slider!("Vertical travel", &mut p.travel[1], -2.0..=2.0);
        }
        Settings::Drift(p) => {
            slider!("Seed", &mut p.seed, 0..=65535);
            slider!("Particles", &mut p.count, 1..=Drift::LIMIT);
            slider!("Flow speed", &mut p.speed, 0.0..=1.0);
            slider!("Drag", &mut p.drag, 0.0..=20.0);
            slider!("Seconds", &mut p.seconds, 0.0..=Drift::seconds_limit(p.count));
            slider!("Radius px", &mut p.size, 0.0..=Drift::radius_limit(p.count));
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
            let max_count = if simulation || inputs.is_some_and(|info| info.reads_time) { Formation::MOTION_LIMIT } else { Formation::LIMIT };
            slider!("Layers", &mut layout.count, 1..=max_count);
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

pub fn sample_settings(ui: &mut Ui, view: &mut View, operation: Reference, brushes: &[String], timed: bool) -> bool {
    let mut changed = false;
    if operation == Reference::Formation {
        changed |= ui.add(egui::Slider::new(&mut view.orbit, -180.0..=180.0).text("Orbit view °")).changed();
    }
    if (operation == Reference::Formation && timed) || operation == Reference::Motion {
        changed |= ui.add(egui::Slider::new(&mut view.time, 0..=Formation::SAMPLES - 1).text("Motion sample")).changed();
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
        Reference::Timing => "Source is selection rank from 0 to 1. X scales the signed frame limit. For easing, XY set the incoming and outgoing influence. Direct transfers use no program.",
        Reference::Motion => "Source gives local progress, layer order and global time. Return X and Y progress and opacity.",
        Reference::Drift => "Source repeats time. Return age, size and intensity multipliers.",
        Reference::Formation => "Source repeats the instance fraction. API 1.20 adds time across the layer. Return normalized x, y and depth.",
        Reference::Grade => "Source is RGB after saturation, contrast and any embedded look. Output supplies table RGB.",
        Reference::Portrait => "Source is RGB after retouch. Position gives centered x and y coordinates and zero depth.",
        Reference::Beacon => "Source repeats time from 0 to 1. Return x, y and brightness.",
        Reference::Dialogue => {
            "Source is left RMS, right RMS and time. Return two votes and a switch gate. Add ducking for optional mic weights and fades."
        }
        Reference::Mend => "Source is donor RGB. Return the repair color. Brush and selection set opacity.",
    });
    ui.monospace("input = source\ngain = slider 0.8 0 1 Gain\nresult = mul input gain");
    ui.weak("Use a name once. The last assignment is the result. Up to 128 lines and 32 controls on v16 visual hosts. Dialogue supports 64 lines and 16 controls.");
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
    Exposure(exposure::Graph),
    Scene(TextureHandle),
    Images { before: TextureHandle, after: TextureHandle, caption: String },
    Timeline { levels: Vec<[f32; 2]>, cuts: Vec<Cut>, regions: Option<Vec<Region>>, volume: Option<Vec<craft_plugin_lab::dialogue::VolumeKey>> },
}

impl Display {
    pub fn load(ctx: &egui::Context, output: Output) -> Self {
        match output {
            Output::Exposure { values, curve, local } => Self::Exposure(exposure::Graph::new(values, curve, local)),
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
            Output::Shots { levels, cuts, regions, volume } => Self::Timeline { levels, cuts, regions, volume },
        }
    }

    pub fn show(
        &self,
        ui: &mut Ui,
        split: &mut f32,
        held: &mut usize,
        controls: &[craft_plugin_review::Control],
        selected: &mut Option<String>,
    ) -> Option<(craft_plugin_review::ControlPoint, [f32; 2])> {
        let mut update = None;
        match self {
            Self::Exposure(graph) => graph.show(ui, held),
            Self::Scene(texture) => {
                let side = ui.available_width().min(384.0);
                ui.add(egui::Image::from_texture(texture).fit_to_exact_size(vec2(side, side)));
                ui.small("Faceted layout preview. Check materials, lighting and the active camera in EffectCraft.");
            }
            Self::Images { before, after, caption } => {
                let mut points = craft_plugin_review::Control::points(controls);
                points.retain(|p| [p.x, p.y].into_iter().all(|i| craft_plugin_review::Control::visible(controls, i, &[])));
                if !points.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.selectable_value(selected, None, "Compare");
                        for point in &points {
                            ui.selectable_value(selected, Some(point.label.clone()), point.label.as_str());
                        }
                    });
                }
                let active = points.into_iter().find(|p| selected.as_ref() == Some(&p.label));
                let [width, height] = before.size();
                let ratio = height as f32 / width as f32;
                let w = ui.available_width().min(700.0).min(460.0 / ratio);
                let (rect, drag) = ui.allocate_exact_size(vec2(w, w * ratio), egui::Sense::click_and_drag());
                if active.is_none()
                    && rect.is_positive()
                    && let Some(p) = drag.interact_pointer_pos()
                {
                    *split = ((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
                }
                let x = rect.left() + rect.width() * *split;
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                ui.painter().image(after.id(), rect, uv, Color32::WHITE);
                if active.is_none() && *split > 0.0 {
                    let left = Rect::from_min_max(rect.min, pos2(x, rect.bottom()));
                    ui.painter().with_clip_rect(left.intersect(ui.clip_rect())).image(before.id(), rect, uv, Color32::WHITE);
                    ui.painter().vline(x, rect.y_range(), (1.5, Color32::WHITE));
                }
                if let Some(point) = active {
                    let original = [controls[point.x].default, controls[point.y].default];
                    let mut xy = original;
                    if rect.is_positive()
                        && (drag.is_pointer_button_down_on() || drag.clicked() || drag.drag_stopped())
                        && let Some(p) = drag.interact_pointer_pos()
                    {
                        xy = [((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0), ((p.y - rect.top()) / rect.height()).clamp(0.0, 1.0)];
                        if xy != original && (drag.clicked() || drag.drag_stopped()) {
                            update = Some((point, xy));
                        }
                    }
                    let center = rect.min + vec2(rect.width() * xy[0], rect.height() * xy[1]);
                    ui.painter().circle_stroke(center, 8.0, (4.0, Color32::BLACK));
                    ui.painter().circle_stroke(center, 8.0, (2.0, Color32::WHITE));
                    ui.painter().circle_filled(center, 2.5, ui.visuals().selection.bg_fill);
                    ui.weak(format!("X {:.3}   Y {:.3}   ·   Release to update both defaults", xy[0], xy[1]));
                } else {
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
                }
                ui.small(caption.as_str());
            }
            Self::Timeline { levels, cuts, regions, volume } => {
                timeline(ui, levels, cuts);
                if let Some(keys) = volume {
                    volume_plot(ui, keys, levels.len());
                }
                if let Some(r) = regions {
                    activity(ui, r, levels.len());
                }
            }
        }
        update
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

pub fn tool_defaults(ui: &mut Ui, draft: &mut craft_plugin_review::Draft) -> bool {
    use craft_plugin_review::recipe::{API, ToolDefaults};
    let (title, initial) = match draft.settings.operation() {
        Reference::Dialogue => ("Include marker defaults", ToolDefaults::Regions { floor_db: -45.0, overlap_db: 6.0, min_windows: 3 }),
        Reference::Formation => {
            ("Include rig defaults", ToolDefaults::Rig { distance_zoom: 1.0, follow: false, face: true, group: true, segments: 24 })
        }
        _ => return false,
    };
    let mut enabled = draft.tool.is_some();
    let mut changed = ui.checkbox(&mut enabled, title).changed();
    if changed {
        draft.tool = enabled.then_some(initial);
        draft.api = API;
    }
    match draft.tool.as_mut() {
        Some(ToolDefaults::Rig { distance_zoom, follow, face, group, segments }) => {
            ui.weak("Native rig settings. The artist chooses whether to use a camera before enabling.");
            changed |= ui.checkbox(group, "Parent under a 3D null").changed();
            changed |= ui.add(egui::Slider::new(segments, 8..=64).text("Round segments")).changed();
            changed |= ui.add(egui::Slider::new(distance_zoom, 0.1..=20.0).logarithmic(true).text("Distance × zoom")).changed();
            changed |= ui.checkbox(follow, "Follow the chosen camera").changed();
            changed |= ui.checkbox(face, "Rotate with camera").changed();
        }
        Some(ToolDefaults::Regions { floor_db, overlap_db, min_windows }) => {
            ui.weak("Activity markers use the measured audio levels. The artist reviews markers separately from picture cuts.");
            changed |= ui.add(egui::Slider::new(floor_db, -90.0..=-6.0).text("Floor (dBFS)")).changed();
            changed |= ui.add(egui::Slider::new(overlap_db, 0.0..=24.0).text("Overlap (dB)")).changed();
            changed |= ui.add(egui::Slider::new(min_windows, 1..=100).text("Minimum (100 ms)")).changed();
        }
        None => {}
    }
    changed
}

fn activity(ui: &mut Ui, regions: &[Region], windows: usize) {
    let span = windows.max(1) * WINDOW;
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), egui::Sense::hover());
    let x = |sample: usize| rect.left() + rect.width() * sample as f32 / span as f32;
    let mut hover = None;
    for r in regions {
        let (label, color) = match r.kind {
            RegionKind::Quiet => ("Quiet", ui.visuals().weak_text_color()),
            RegionKind::Left => ("A", Color32::from_rgb(41, 165, 179)),
            RegionKind::Right => ("B", Color32::from_rgb(233, 152, 83)),
            RegionKind::Both => ("Both", Color32::from_rgb(183, 151, 228)),
        };
        let area = Rect::from_min_max(pos2(x(r.start), rect.top()), pos2(x(r.end), rect.bottom()));
        ui.painter().rect_filled(area, 1, color);
        if area.width() > 38.0 {
            ui.painter().text(area.center(), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(12.0), Color32::BLACK);
        }
        if response.hover_pos().is_some_and(|p| area.contains(p)) {
            hover = Some(format!("{label} · {:.1}–{:.1} s · {:.1} dBFS peak RMS", r.start as f32 / 48000.0, r.end as f32 / 48000.0, r.peak_db));
        }
    }
    ui.small(hover.unwrap_or_else(|| format!("{} activity regions · hover to inspect · gaps are below the duration limit", regions.len())));
}

pub fn volume_settings(ui: &mut Ui, view: &mut View) -> bool {
    ui.weak("Preview only. The artist authorizes a clip and sets these limits in FilmCraft.");
    let mut changed = ui.add(egui::Slider::new(&mut view.threshold_db, -90.0..=-6.0).text("Threshold (dBFS)")).changed();
    changed |= ui.add(egui::Slider::new(&mut view.reduction_db, 1.0..=24.0).text("Maximum drop (dB)")).changed();
    changed
}

fn volume_plot(ui: &mut Ui, keys: &[craft_plugin_lab::dialogue::VolumeKey], windows: usize) {
    let span = (windows * WINDOW) as f32;
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 76.0), egui::Sense::hover());
    let ink = ui.visuals().selection.stroke.color;
    let point = |k: &craft_plugin_lab::dialogue::VolumeKey| {
        pos2(rect.left() + rect.width() * k.sample as f32 / span, rect.top() + rect.height() * k.reduction_db / 24.0)
    };
    ui.painter().rect_filled(rect, 2, ui.visuals().faint_bg_color);
    let mut label = None;
    for pair in keys.windows(2) {
        let a = point(&pair[0]);
        let b = point(&pair[1]);
        ui.painter().line_segment([a, b], egui::Stroke::new(1.5, ink));
        if let Some(mouse) = response.hover_pos()
            && (a.x..=b.x).contains(&mouse.x)
            && b.x > a.x
        {
            let t = (mouse.x - a.x) / (b.x - a.x);
            let y = a.y + t * (b.y - a.y);
            let db = 24.0 * (y - rect.top()) / rect.height();
            let time = (mouse.x - rect.left()) / rect.width() * span / 48000.0;
            ui.painter().circle_filled(pos2(mouse.x, y), 3.0, ink);
            label = Some(format!("{time:.2} s · {db:.1} dB reduction"));
        }
    }
    ui.small(label.unwrap_or_else(|| format!("{} Volume keys · top 0 dB · bottom −24 dB · hover to inspect", keys.len())));
}
