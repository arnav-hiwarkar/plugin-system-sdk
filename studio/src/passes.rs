use craft_plugin_review::{
    Draft, Settings,
    recipe::{
        API, Formation, Simulation,
        optics::{Optics, Pass},
    },
};
use eframe::egui::{self, Ui};

pub const GUIDE: &str = "Source is pass order from 0 to 1 (0 for a single pass). RGB multiplies gain, threshold and radius or softness. Lens uses bend, fringe and vignette. Grain uses amplitude, color and cell size. CRT uses scan, grille and split. Line screens use depth, phase and gain. Kernels use amount, gain and bias. Removing the final pass restores ordinary RGB grading.";

/// Bind all controls before selecting a stage. Shortening a recipe before
/// binding would move the remaining field samples to different positions.
pub fn bound(draft: &craft_plugin_review::recipe::Recipe) -> Result<Vec<Pass>, String> {
    let (Some(plan), Settings::Grade { contrast, saturation, strength }) = (&draft.optics, &draft.settings) else {
        return Ok(Vec::new());
    };
    Ok(plan.bind(draft.field.as_ref(), *contrast, *saturation, *strength)?.passes().to_vec())
}

fn name(pass: &Pass) -> &'static str {
    match pass {
        Pass::Aperture { .. } => "Aperture glow",
        Pass::Lens { .. } => "Lens",
        Pass::Grain { .. } => "Grain",
        Pass::Diffusion { .. } => "Diffusion",
        Pass::SoftGlow { .. } => "Soft glow",
        Pass::Bloom { .. } => "Bloom",
        Pass::Contour { .. } => "Gradient contour",
        Pass::Outline { .. } => "Outline",
        Pass::Raster { .. } => "Line screen",
        Pass::Crt { .. } => "CRT",
        Pass::Kernel { .. } => "Custom kernel",
    }
}

fn summary(pass: Pass) -> String {
    match pass {
        Pass::Lens { bend, fringe, shade } => format!("bend {bend:.3} · fringe {fringe:.3} · vignette {shade:.3}"),
        Pass::Grain { amount, chroma, cell, seed } => format!("amplitude {amount:.3} · color {chroma:.3} · {cell} px · seed {seed}"),
        Pass::Aperture { radius, threshold, gain, .. }
        | Pass::Diffusion { radius, threshold, gain, .. }
        | Pass::SoftGlow { radius, threshold, gain, .. }
        | Pass::Bloom { radius, threshold, gain, .. } => format!("radius {radius} px · threshold {threshold:.3} · gain {gain:.3}"),
        Pass::Contour { threshold, softness, gain, .. } | Pass::Outline { threshold, softness, gain, .. } => {
            format!("threshold {threshold:.3} · softness {softness:.3} · gain {gain:.3}")
        }
        Pass::Raster { lines, depth, phase, gain } => format!("{lines} lines · depth {depth:.3} · phase {phase:.3} · gain {gain:.3}"),
        Pass::Crt { pitch, scan, grille, split } => format!("pitch {pitch} px · scan {scan:.3} · grille {grille:.3} · split {split} px"),
        Pass::Kernel { amount, gain, bias, .. } => format!("amount {amount:.3} · gain {gain:.3} · bias {bias:.3}"),
    }
}

/// Change the sample only. Never rewrite the draft or its numbered pass list.
pub fn inspect(ui: &mut Ui, passes: &[Pass], through: &mut Option<usize>) -> bool {
    if passes.is_empty() {
        return false;
    }
    let before = *through;
    if passes.len() > 1 {
        ui.horizontal_wrapped(|ui| {
            ui.label("Preview through");
            for (i, pass) in passes[..passes.len() - 1].iter().enumerate() {
                ui.selectable_value(through, Some(i + 1), format!("{} · {}", i + 1, name(pass)));
            }
            ui.selectable_value(through, None, "Full stack");
        });
    }
    if through.is_some() {
        ui.strong("Partial preview at the current Strength. Select Full stack to export.");
    }
    egui::CollapsingHeader::new("Effective values at full resolution").default_open(true).show(ui, |ui| {
        for (i, pass) in passes.iter().enumerate() {
            ui.label(format!("{} · {} · {}", i + 1, name(pass), summary(*pass)));
        }
        ui.weak("Values include your program and current controls. A scaled preview can use a smaller radius.");
    });
    *through != before
}

pub fn edit(ui: &mut Ui, draft: &mut Draft, timed: bool) -> bool {
    let changed = match &draft.settings {
        Settings::Grade { .. } if draft.lut.is_none() => optics(ui, &mut draft.optics),
        Settings::Formation(layout) => simulation(ui, &mut draft.simulation, layout.count, timed, false),
        Settings::Motion(m) if !m.text_only || draft.simulation.is_some() => simulation(ui, &mut draft.simulation, 12, false, true),
        _ => false,
    };
    if changed {
        draft.api = API;
    }
    changed
}

fn optics(ui: &mut Ui, plan: &mut Option<Optics>) -> bool {
    let mut changed = false;
    let count = plan.as_ref().map_or(0, |p| p.passes.len());
    ui.separator();
    ui.strong(format!("Optical passes · {count}/4"));
    ui.collapsing("How the program scales these values", |ui| {
        ui.label(GUIDE);
    });
    let mut action = None;
    if let Some(stack) = plan {
        for (i, pass) in stack.passes.iter_mut().enumerate() {
            ui.push_id(("optics", i), |ui| {
                let name = name(pass);
                ui.horizontal_wrapped(|ui| {
                    ui.strong(format!("{} · {name}", i + 1));
                    if i > 0 && ui.small_button("Earlier").clicked() {
                        action = Some((i, Some(i - 1)));
                    }
                    if i + 1 < count && ui.small_button("Later").clicked() {
                        action = Some((i, Some(i + 1)));
                    }
                    if ui.small_button("Remove").clicked() {
                        action = Some((i, None));
                    }
                });
                changed |= controls(ui, pass);
            });
        }
        if let Some((i, to)) = action {
            match to {
                Some(j) => stack.passes.swap(i, j),
                None => {
                    stack.passes.remove(i);
                }
            }
            if stack.passes.is_empty() {
                *plan = None;
            }
            changed = true;
        }
    }
    ui.add_enabled_ui(count < 4, |ui| {
        ui.horizontal_wrapped(|ui| {
            for (label, pass) in [
                (
                    "+ Contour",
                    Pass::Contour {
                        threshold: 0.12,
                        softness: 0.18,
                        gain: 1.5,
                        colors: [[0.0, 0.8, 1.], [0.8, 0.1, 1.], [1., 0.3, 0.04]],
                        background: 0.15,
                        vertical: false,
                        alpha_edges: false,
                    },
                ),
                ("+ Lens", Pass::Lens { bend: 0.12, fringe: 0.18, shade: 0.4 }),
                ("+ Grain", Pass::Grain { amount: 0.02, chroma: 0.25, cell: 2, seed: 137 }),
                (
                    "+ Aperture glow",
                    Pass::Aperture { radius: 16, threshold: 0.25, knee: 0.05, gain: 2., tint: [1.; 3], blades: 6, angle: 0., aspect: 1. },
                ),
                ("+ Diffusion", Pass::Diffusion { radius: 12, threshold: 0.5, knee: 0.0, gain: 2.0, tint: [1.0; 3], perceptual: true }),
                ("+ Soft glow", Pass::SoftGlow { radius: 18, threshold: 0.35, knee: 0.12, gain: 0.8, tint: [1.0; 3] }),
                ("+ Bloom", Pass::Bloom { radius: 12, threshold: 0.65, knee: 0.2, gain: 1.0, tint: [1.0; 3] }),
                ("+ Outline", Pass::Outline { threshold: 0.25, softness: 0.15, gain: 1.0, tint: [0.2, 0.8, 1.0] }),
                ("+ Kernel", Pass::Kernel { weights: [0.0, -1.0, 0.0, -1.0, 5.0, -1.0, 0.0, -1.0, 0.0], amount: 0.4, gain: 1.0, bias: 0.0 }),
                ("+ Line screen", Pass::Raster { lines: 72, depth: 0.55, phase: 0.0, gain: 1.0 }),
                ("+ CRT", Pass::Crt { pitch: 6, scan: 0.3, grille: 0.2, split: 1 }),
            ] {
                if ui.button(label).clicked() && plan.as_ref().is_none_or(|p| p.passes.len() < 4) {
                    plan.get_or_insert_with(|| Optics { version: 1, passes: Vec::new() }).passes.push(pass);
                    changed = true;
                }
            }
        });
    });
    if changed && let Some(stack) = plan {
        stack.version = if stack.passes.iter().any(|p| matches!(p, Pass::Aperture { .. })) {
            7
        } else if stack.passes.iter().any(|p| matches!(p, Pass::Contour { .. })) {
            6
        } else if stack.passes.iter().any(|p| matches!(p, Pass::Lens { .. } | Pass::Grain { .. })) {
            5
        } else if stack.passes.iter().any(|p| matches!(p, Pass::Diffusion { .. })) {
            4
        } else if stack.passes.iter().any(|p| matches!(p, Pass::Raster { .. } | Pass::SoftGlow { .. })) {
            3
        } else if stack.passes.iter().any(|p| matches!(p, Pass::Kernel { .. })) {
            2
        } else {
            1
        };
    }
    changed
}

fn controls(ui: &mut Ui, pass: &mut Pass) -> bool {
    let mut changed = false;
    macro_rules! slider {
        ($name:literal,$v:expr,$range:expr) => {
            changed |= ui.add(egui::Slider::new($v, $range).text($name)).changed()
        };
    }
    match pass {
        Pass::Lens { bend, fringe, shade } => {
            slider!("Barrel bend", bend, 0.0..=1.0);
            slider!("Color fringe", fringe, 0.0..=1.0);
            slider!("Vignette", shade, 0.0..=1.0);
            ui.weak("Samples outward from the image center. Outside the image is black. Alpha stays in place.");
        }
        Pass::Grain { amount, chroma, cell, seed } => {
            slider!("Linear amplitude", amount, 0.0..=0.5);
            slider!("Color variation", chroma, 0.0..=1.0);
            slider!("Cell size px", cell, 1..=32);
            ui.horizontal(|ui| {
                ui.label("Fixed seed");
                changed |= ui.add(egui::DragValue::new(seed)).changed();
            });
            ui.weak("Static texture. The same seed and dimensions produce the same pattern on every frame.");
        }
        Pass::Aperture { radius, knee, blades, angle, aspect, .. } => {
            slider!("Radius px", radius, 1..=96);
            slider!("Knee", knee, 0.0..=4.0);
            let mut circular = *blades == 0;
            if ui.checkbox(&mut circular, "Round aperture").changed() {
                *blades = if circular { 0 } else { 6 };
                changed = true;
            }
            if !circular {
                slider!("Blades", blades, 3..=12);
                slider!("Rotation °", angle, -180.0..=180.0);
            }
            slider!("Height ratio", aspect, 0.125..=1.0);
            ui.weak("Linear highlights · CPU rendering. A smaller height ratio stretches the glow horizontally.");
        }
        Pass::Diffusion { radius, knee, perceptual, .. } => {
            slider!("Decay radius px", radius, 1..=96);
            slider!("Knee", knee, 0.0..=4.0);
            changed |= ui.checkbox(perceptual, "Perceptual transfer").changed();
            ui.weak("Exponential spread. Perceptual mode measures and adds light on an sRGB-shaped curve in the current primaries.");
        }
        Pass::SoftGlow { radius, knee, .. } | Pass::Bloom { radius, knee, .. } => {
            slider!("Radius px", radius, 1..=96);
            slider!("Knee", knee, 0.0..=4.0);
        }
        Pass::Contour { threshold, softness, gain, colors, background, vertical, alpha_edges } => {
            changed |= ui.checkbox(alpha_edges, "Follow alpha instead of brightness").changed();
            if *alpha_edges {
                ui.weak("Use a cutout. Fully opaque images have no internal alpha edges.");
            }
            changed |= ui.checkbox(vertical, "Vertical gradient").changed();
            ui.horizontal_wrapped(|ui| {
                for (rgb, label) in colors.iter_mut().zip(["Start", "Middle", "End"]) {
                    ui.label(label);
                    changed |= ui.color_edit_button_rgb(rgb).changed();
                }
            });
            slider!("Threshold", threshold, 0.0..=16.);
            slider!("Softness", softness, 0.001..=4.);
            slider!("Gain", gain, 0.0..=8.);
            slider!("Keep original", background, 0.0..=1.);
        }
        Pass::Outline { softness, .. } => {
            slider!("Softness", softness, 0.001..=4.0);
        }
        Pass::Kernel { weights, amount, gain, bias } => {
            ui.weak("3 × 3 weights · top left to bottom right · absolute sum up to 16");
            for row in weights.chunks_exact_mut(3) {
                ui.horizontal(|ui| {
                    for w in row {
                        changed |= ui.add(egui::DragValue::new(w).range(-16.0..=16.0).speed(0.025)).changed();
                    }
                });
            }
            ui.horizontal_wrapped(|ui| {
                for (name, preset) in [
                    ("Sharpen", [0.0, -1.0, 0.0, -1.0, 5.0, -1.0, 0.0, -1.0, 0.0]),
                    ("Soften", [0.0625, 0.125, 0.0625, 0.125, 0.25, 0.125, 0.0625, 0.125, 0.0625]),
                    ("Relief", [-2.0, -1.0, 0.0, -1.0, 1.0, 1.0, 0.0, 1.0, 2.0]),
                ] {
                    if ui.button(name).clicked() {
                        *weights = preset;
                        changed = true;
                    }
                }
            });
            slider!("Amount", amount, 0.0..=1.0);
            slider!("Filter gain", gain, 0.0..=2.0);
            slider!("Bias", bias, -2.0..=2.0);
        }
        Pass::Raster { lines, depth, phase, gain } => {
            slider!("Lines per frame", lines, 1..=2160);
            slider!("Depth", depth, 0.0..=1.0);
            slider!("Phase", phase, 0.0..=1.0);
            slider!("Line gain", gain, 0.0..=2.0);
            ui.weak("The preview averages bands finer than two pixels. Lower the line count to inspect the pattern.");
        }
        Pass::Crt { pitch, scan, grille, split } => {
            slider!("Pitch px", pitch, 2..=64);
            slider!("Scan", scan, 0.0..=1.0);
            slider!("Grille", grille, 0.0..=1.0);
            slider!("Split px", split, 0..=32);
        }
    }
    if let Pass::Aperture { threshold, gain, tint, .. }
    | Pass::Diffusion { threshold, gain, tint, .. }
    | Pass::SoftGlow { threshold, gain, tint, .. }
    | Pass::Bloom { threshold, gain, tint, .. }
    | Pass::Outline { threshold, gain, tint, .. } = pass
    {
        slider!("Threshold", threshold, 0.0..=16.0);
        slider!("Gain", gain, 0.0..=8.0);
        ui.horizontal(|ui| {
            changed |= ui.color_edit_button_rgb(tint).changed();
            ui.label("Light tint");
        });
    }
    changed
}

fn simulation(ui: &mut Ui, simulation: &mut Option<Simulation>, count: u8, timed: bool, layers: bool) -> bool {
    let mut enabled = simulation.is_some();
    let available = !timed && count <= Formation::MOTION_LIMIT;
    ui.separator();
    let mut changed = ui.add_enabled(enabled || available, egui::Checkbox::new(&mut enabled, "Simulate contacts")).changed();
    if !available {
        ui.weak("Use a static starting layout with up to 48 bodies.");
    }
    if changed {
        *simulation = enabled
            .then(|| if layers { Simulation { version: 2, layer_radius: Some(0.045), ..Simulation::default() } } else { Simulation::default() });
    }
    let Some(s) = simulation else { return changed };
    if let Some(r) = &mut s.layer_radius {
        ui.weak("Disc contacts at selected layer pivots · units use the shorter side. Studio shows five example pivots. Entrance offsets and fades are added after physics.");
        changed |= ui.add(egui::Slider::new(r, 0.005..=0.25).text("Disc radius")).changed();
    } else {
        ui.weak("Sphere contacts · 256 fixed steps · 33 poses across the anchor span");
    }
    for (name, v) in [("Gravity", &mut s.gravity), ("Velocity", &mut s.velocity)] {
        ui.horizontal_wrapped(|ui| {
            ui.label(name);
            for (axis, value) in ["X", "Y", "Z"].into_iter().take(if layers { 2 } else { 3 }).zip(v) {
                changed |= ui.add(egui::DragValue::new(value).range(-4.0..=4.0).speed(0.01).prefix(format!("{axis} "))).changed();
            }
        });
    }
    for (name, v, range) in [
        ("Seconds", &mut s.seconds, 0.1..=4.0),
        ("Floor Y", &mut s.floor, -1.0..=1.0),
        ("Bounce", &mut s.bounce, 0.0..=1.0),
        ("Drag", &mut s.drag, 0.0..=1.0),
        ("Spring strength", &mut s.tether, 0.0..=1.0),
    ] {
        changed |= ui.add(egui::Slider::new(v, range).text(name)).changed();
    }
    let can_pin = count >= 2 || s.pin_first;
    changed |= ui.add_enabled(can_pin, egui::Checkbox::new(&mut s.pin_first, "Anchor first body")).changed();
    changed
}
