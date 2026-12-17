use crate::media::Media;
use craft_brush_pack::{EXAMPLE_PACK, KNOWN_CAPABILITIES, Pack, StrokePoint};
use craft_plugin_lab::{
    beacon::{self, Flare},
    dialogue::{self, Levels, Tracks},
    mend::Mend,
    portrait::{Pass, Selection},
};
use craft_plugin_review::{Settings, recipe::Recipe};
use std::sync::atomic::{AtomicBool, Ordering};

const W: usize = 384;
const H: usize = 216;
const WINDOWS: usize = 200;

pub enum Output {
    Exposure { values: Vec<f32>, curve: craft_plugin_lab::pulse::Curve, local: bool },
    Scene(Vec<u8>),
    Picture { size: [usize; 2], before: Vec<u8>, after: Vec<u8>, caption: String },
    Shots { levels: Vec<[f32; 2]>, cuts: Vec<dialogue::Cut>, regions: Option<Vec<dialogue::Region>>, volume: Option<Vec<dialogue::VolumeKey>> },
}

#[derive(Clone, Copy)]
pub struct View {
    pub held: usize,
    pub through: Option<usize>,
    pub orbit: f32,
    pub time: usize,
    pub brush: usize,
    pub pressure: f32,
    pub threshold_db: f32,
    pub reduction_db: f32,
    pub paint: bool,
    #[cfg(feature = "gpu-preview")]
    pub gpu: bool,
    pub focus: [f32; 2],
}

impl Default for View {
    fn default() -> Self {
        Self {
            held: 1,
            through: None,
            orbit: 0.0,
            time: 16,
            brush: 0,
            pressure: 1.0,
            threshold_db: -45.0,
            reduction_db: 12.0,
            paint: false,
            #[cfg(feature = "gpu-preview")]
            gpu: false,
            focus: [0.5, 0.5],
        }
    }
}

fn frame(input: &mut [[u8; 4]], generated: bool) -> Vec<[f32; 4]> {
    input
        .iter_mut()
        .map(|p| {
            if generated {
                for v in &mut p[..3] {
                    *v /= 3;
                }
            }
            let [r, g, b, _] = *p;
            [f32::from(r) / 255.0, f32::from(g) / 255.0, f32::from(b) / 255.0, 1.0]
        })
        .collect()
}

fn picture() -> Vec<[u8; 4]> {
    let mut out = Vec::with_capacity(W * H);
    for y in 0..H {
        for x in 0..W {
            let u = x as f32 / W as f32;
            let v = y as f32 / H as f32;
            let mut rgb = [0.08 + 0.57 * u, 0.14 + 0.56 * (1.0 - v), 0.22 + 0.55 * (1.0 - u)];
            if v > 0.64 {
                rgb = [0.67 - 0.22 * v, 0.42 - 0.16 * v, 0.29 - 0.1 * v];
            }
            for (cx, cy, r, color) in
                [(108.0, 100.0, 66.0, [1.0, 0.42, 0.14]), (237.0, 89.0, 76.0, [0.16, 0.65, 0.87]), (296.0, 135.0, 42.0, [0.96, 0.83, 0.48])]
            {
                let dx = (x as f32 - cx) / r;
                let dy = (y as f32 - cy) / r;
                let zz = 1.0 - dx * dx - dy * dy;
                if zz >= 0.0 {
                    let l = (0.64 * zz.sqrt() - 0.46 * dx - 0.59 * dy).max(0.0);
                    rgb = color.map(|c| c * (0.16 + 0.84 * l) + 0.38 * l.powi(32));
                }
            }
            let grain = (((x * 127 + y * 271 + x * y * 3) % 41) as f32 - 20.0) * 0.0018;
            if y >= H - 22 {
                let ramp = (x % 64) as f32 / 63.0;
                rgb = [
                    [ramp; 3],
                    [ramp, 0.08, 0.10],
                    [0.06, ramp, 0.14],
                    [0.09, 0.22, ramp],
                    [ramp, 0.78 * ramp, 0.51 * ramp],
                    [1.0 - ramp, 0.56, ramp],
                ][x / 64];
            } else {
                rgb = rgb.map(|c| c + grain);
            }
            let [r, g, b] = rgb.map(|c| (c * 255.0).round() as u8);
            out.push([r, g, b, 255]);
        }
    }
    out
}

fn describe(e: impl std::fmt::Debug) -> String {
    format!("Sample preview refused. {e:?}")
}

fn microphones() -> Result<Tracks, String> {
    use dialogue::WINDOW;
    let mut tracks = Tracks::new(WINDOWS * WINDOW)?;
    let mut levels = Vec::with_capacity(WINDOWS);
    let mut pcm = vec![0.0; 10 * WINDOW];
    for second in 0..WINDOWS / 10 {
        for i in 0..10 {
            let t = second * 10 + i;
            let loud = 0.14 + 0.12 * ((t as f32) * 0.32).sin().abs();
            let quiet = 0.03 + 0.014 * ((t as f32) * 0.4).cos();
            let pair = match t {
                31..=55 | 83..=110 | 142..=183 => [quiet, loud],
                56..=63 | 119..=127 => [0.14, 0.16],
                72..=77 | 184..=189 => [0.0, 0.0],
                _ => [loud, quiet],
            };
            levels.push(pair);
        }
        let mut channel = |ch: usize| {
            for (sample, pair) in pcm.chunks_exact_mut(WINDOW).zip(&levels[second * 10..]) {
                sample.fill(pair[ch]);
            }
            Levels::read([&pcm, &pcm], pcm.len()).map_err(describe)
        };
        tracks.append([channel(0)?, channel(1)?])?;
    }
    Ok(tracks)
}

fn stroke(view: View, size: [usize; 2], generated: bool) -> [Vec<StrokePoint>; 1] {
    let pressure = view.pressure;
    if generated {
        return [vec![StrokePoint { x: 205.5, y: 68.5, pressure }, StrokePoint { x: 219.5, y: 116.5, pressure }]];
    }
    let [w, h] = size.map(|d| d as f32);
    let [x, y] = view.focus;
    let point = |offset: f32| StrokePoint { x: x * (w - 1.0) + 0.5, y: ((y + offset).clamp(0.0, 1.0) * (h - 1.0)) + 0.5, pressure };
    [vec![point(-0.05), point(0.05)]]
}

pub fn pack(recipe: &Recipe) -> Result<Pack, String> {
    match &recipe.brushes {
        Some(file) => file.bind(&KNOWN_CAPABILITIES),
        None => Pack::load(EXAMPLE_PACK, &KNOWN_CAPABILITIES),
    }
    .map_err(describe)
}

fn paint(recipe: &Recipe, view: View, size: [usize; 2], generated: bool, cancelled: impl Fn() -> bool) -> Result<craft_brush_pack::Mask, String> {
    let brushes = pack(recipe)?;
    let brush = brushes.brushes().get(view.brush).ok_or("Choose an available brush.")?;
    brush.coverage_until(size[0], size[1], &stroke(view, size, generated), [0.0, 0.0], cancelled).map_err(describe)
}

fn checked_picture(
    gpu: Option<&dyn craft_plugin_lab::portrait::PixelAccelerator>,
    cancelled: impl Fn() -> bool,
    mut render: impl FnMut(Option<&dyn craft_plugin_lab::portrait::PixelAccelerator>) -> Result<craft_plugin_lab::portrait::Output, &'static str>,
) -> Result<(craft_plugin_lab::portrait::Output, &'static str), &'static str> {
    let candidate = render(gpu)?;
    if !candidate.accelerated {
        return Ok((candidate, if gpu.is_some() { "CPU fallback" } else { "CPU" }));
    }
    let reference = render(None)?;
    if candidate.rgb.len() != reference.rgb.len() {
        return Ok((reference, "CPU · incomplete GPU output"));
    }
    for (a, b) in candidate.rgb.chunks(4096).zip(reference.rgb.chunks(4096)) {
        if cancelled() {
            return Err("Preview cancelled.");
        }
        if a != b {
            return Ok((reference, "CPU · GPU differed"));
        }
    }
    Ok((candidate, "GPU · CPU matched"))
}

pub fn render(recipe: Recipe, view: View, media: Option<&Media>, stop: &AtomicBool) -> Result<Output, String> {
    let cancelled = || stop.load(Ordering::Relaxed);
    if let Settings::Pulse { radius, max_stops, cut, strength } = recipe.settings {
        use craft_plugin_lab::pulse::{Pulse, Reading};
        let pulse = Pulse { radius, max_stops, cut, strength };
        if let Some(media) = media {
            let Media::Sequence(sequence) = media else { return Err("Choose a frame sequence.".into()) };
            let curve = pulse.correct(&sequence.readings, recipe.field.as_ref())?;
            let values = sequence.readings.iter().map(Reading::exposure).collect();
            return Ok(Output::Exposure { values, curve, local: true });
        }
        let measured = recipe.field.as_ref().is_some_and(|f| f.uses_meter());
        let mut levels = Vec::with_capacity(120);
        let mut values = Vec::with_capacity(120);
        let mut pixels = [0.0; 8 * 6 * 4];
        for i in 0..120 {
            if cancelled() {
                return Err("Preview cancelled.".into());
            }
            let t = i as f32;
            let ev = if i < 60 { -3.5 + 0.012 * t } else { -5.5 + 0.006 * (t - 60.0) } + 0.24 * (2.6 * t).sin() + 0.05 * (1.4 * t).sin();
            for (j, p) in pixels.chunks_exact_mut(4).enumerate() {
                let bright = (j % 8 < 4) == (i < 60);
                let v = ev.exp2() * if bright { 2.0 } else { 0.5 };
                if !measured {
                    p.copy_from_slice(&[v, v, v, 1.0]);
                } else if j < 4 && i < 60 {
                    p.copy_from_slice(&[1.0, 0.92, 0.78, 1.0]);
                } else {
                    let gain = if i < 60 { [1.6, 0.89, 0.48] } else { [0.45, 1.03, 2.2] };
                    p.copy_from_slice(&[v * gain[0], v * gain[1], v * gain[2], 1.0]);
                }
            }
            let reading = if measured { Reading::measure_signals(8, 6, &pixels)? } else { Reading::measure(8, 6, &pixels)? };
            values.push(reading.exposure());
            levels.push(reading);
        }
        let curve = pulse.correct(&levels, recipe.field.as_ref())?;
        return Ok(Output::Exposure { values, curve, local: false });
    }
    if let Settings::Formation(layout) = recipe.settings {
        let end = craft_plugin_review::recipe::Formation::SAMPLES - 1;
        let image = if let Some(sim) = recipe.simulation {
            craft_plugin_lab::scene::formation::sample_simulation(&layout, recipe.field.as_ref(), sim, view.orbit, view.time.min(end), cancelled)?
        } else {
            craft_plugin_lab::scene::formation::sample_until(
                &layout,
                recipe.field.as_ref(),
                view.orbit,
                view.time.min(end) as f32 / end as f32,
                cancelled,
            )?
        };
        return Ok(Output::Scene(image.rgb.into_flattened()));
    }
    if let Settings::Dialogue { hold_windows, confirm_windows, margin_db } = recipe.settings {
        static DEMO: std::sync::OnceLock<Result<Tracks, String>> = std::sync::OnceLock::new();
        let tracks = match media {
            Some(Media::Mics(tracks)) => tracks,
            Some(_) => return Err("Choose a microphone sample.".into()),
            None => DEMO.get_or_init(microphones).as_ref().map_err(Clone::clone)?,
        };
        let dialogue::Analysis { cuts, automation } =
            tracks.analyze(hold_windows, confirm_windows, margin_db, recipe.field.as_ref(), true, cancelled)?;
        let volume = automation.map(|curve| curve.keys(0..curve.samples(), view.threshold_db, view.reduction_db, cancelled)).transpose()?;
        let regions = if let Some(craft_plugin_review::recipe::ToolDefaults::Regions { floor_db, overlap_db, min_windows }) = recipe.tool {
            Some(tracks.regions(floor_db, overlap_db, min_windows, cancelled)?)
        } else {
            None
        };
        return Ok(Output::Shots { levels: tracks.levels().collect(), cuts, regions, volume });
    }
    let generated = media.is_none();
    let (size, mut input) = match media {
        Some(Media::Mics(_) | Media::Sequence(_)) => return Err("Choose an image sample.".into()),
        Some(Media::Pair { target: p, .. } | Media::Photo(p)) => (p.size, p.pixels.clone()),
        None => ([W, H], picture()),
    };
    let [w, h] = size;

    #[cfg(feature = "gpu-preview")]
    let backend = view.gpu.then_some(&craft_pixel_gpu::Gpu as &dyn craft_plugin_lab::portrait::PixelAccelerator);
    #[cfg(not(feature = "gpu-preview"))]
    let backend = None;
    let (after, caption) = match recipe.settings {
        Settings::Grade { contrast, saturation, strength } => {
            if let Some(plan) = &recipe.optics {
                let stack = plan.bind(recipe.field.as_ref(), contrast, saturation, strength)?;
                let stack = match view.through {
                    Some(count) => stack.preview_through(count)?,
                    None => stack,
                };
                let mask = vec![255; input.len()];
                let selected = Selection::from_rgba8(w, input, mask)?;
                let (out, mode) = checked_picture(backend, cancelled, |device| {
                    selected.render_optics_using(&stack, None, craft_plugin_lab::optics::Primaries::Rec709, device, cancelled)
                })?;
                return Ok(Output::Picture {
                    size: out.size,
                    before: out.before,
                    after: out.thumbnail,
                    caption: format!("{} of {} optical passes · linear sRGB · {mode}", stack.passes().len(), plan.passes.len()),
                });
            }
            let grade = recipe.grade()?;
            let pass = Pass { radius: 1, detail_gain: 1.0, tone_gain: 1.0, field: None };
            let mask = vec![255; input.len()];
            let mut selection = Selection::from_rgba8(w, input, mask)?;
            let (out, mode) = checked_picture(backend, cancelled, |device| selection.render_using(&pass, None, Some(&grade), device, cancelled))?;
            return Ok(Output::Picture {
                size: out.size,
                before: out.before,
                after: out.thumbnail,
                caption: format!("17³ table · numeric SDR RGB · {mode}"),
            });
        }
        Settings::Portrait { radius, detail_gain, tone_gain } => {
            let paint = view.paint.then(|| paint(&recipe, view, size, generated, cancelled)).transpose()?;
            let pass = Pass { radius, detail_gain, tone_gain, field: recipe.field };
            let paired = pass.field.as_ref().is_some_and(|f| f.uses_reference());
            pass.admit(w, h)?;
            let triple = pass.field.as_ref().is_some_and(|f| f.uses_second_reference());
            // Give offset samplers isolated outliers, leaving the supplied media and
            // the rest of the test chart clean for comparison.
            let specks = generated
                && !paired
                && pass.field.as_ref().is_some_and(|f| f.nodes.iter().any(|n| matches!(n, craft_plugin_review::recipe::Node::Offset(_))));
            if specks {
                for y in (16..h - 8).step_by(19) {
                    for x in (16 + y % 13..w - 8).step_by(27) {
                        let v = if (x + y) % 2 == 0 { 255 } else { 0 };
                        input[y * w + x] = [v, v, v, 255];
                    }
                }
            }
            // Generate both aligned donors before moving the middle exposure into the selection.
            let bracket = |gain: f32| {
                input
                    .iter()
                    .map(|p| {
                        let channel = |v: u8| (f32::from(v) * gain).round() as u8;
                        [channel(p[0]), channel(p[1]), channel(p[2]), p[3]]
                    })
                    .collect::<Vec<_>>()
            };
            let dark = (generated && triple).then(|| bracket(0.65));
            let layer = if paired {
                Some(match media {
                    Some(Media::Pair { reference, .. }) => reference.pixels.clone(),
                    None if triple => bracket(1.5),
                    None => (0..w * h)
                        .map(|i| {
                            let (x, y) = (i % w, i / w);
                            let tint = if (x + y) / 24 % 2 == 0 { [250, 146, 47] } else { [52, 160, 217] };
                            [tint[0], tint[1], tint[2], (64 + 191 * x / (w - 1)) as u8]
                        })
                        .collect(),
                    _ => return Err("Choose a target and a reference image together.".into()),
                })
            } else {
                None
            };
            let mask = vec![255; input.len()];
            let mut selection = Selection::from_rgba8(w, input, mask)?;
            if let Some(other) = layer {
                selection = selection.with_reference(other)?;
            }
            if triple {
                let extra = match media {
                    Some(Media::Pair { second: Some(p), .. }) => p.pixels.clone(),
                    None => dark.ok_or("Missing generated dark reference.")?,
                    _ => return Err("Choose a target and two reference images together.".into()),
                };
                selection = selection.with_second_reference(extra)?;
            }
            let (out, mode) = checked_picture(backend, cancelled, |device| selection.render_using(&pass, paint.as_ref(), None, device, cancelled))?;
            let layers = if specks {
                "test specks"
            } else if generated && triple {
                "aligned bright and dark references"
            } else if triple {
                "three layers"
            } else if paired {
                "two layers"
            } else {
                "RGB8"
            };
            let caption = format!("{} of {} covered pixels changed · {layers} · {mode}", out.changed, out.touched);
            return Ok(Output::Picture { size: out.size, before: out.before, after: out.thumbnail, caption });
        }
        Settings::Mend { reach, texture, strength } => {
            let paint = paint(&recipe, view, size, generated, cancelled)?;
            if generated {
                for row in 68..=116 {
                    let col = 205 + ((row - 68) * 14 + 24) / 48;
                    input[row * w + col] = [249, 244, 224, 255];
                }
            }
            let pass = Mend { reach, texture, strength, field: recipe.field };
            let out = pass.render(w, &input, &vec![255; input.len()], Some(&paint), cancelled)?;
            (out.thumbnail, format!("{} painted pixels · opaque scan", out.samples.len()))
        }
        Settings::Timing(timing) => {
            use craft_plugin_review::recipe::{TimingMode, TimingStep};
            let steps = timing.steps(recipe.field.as_ref(), 6)?;
            let mut preview = input.clone();
            let mut labels = Vec::new();
            let mut head = 0i32;
            let mut spans = Vec::new();
            for rank in 0..steps.len() {
                let i = if timing.reverse { steps.len() - rank - 1 } else { rank };
                let (a, b, label) = match steps[i] {
                    TimingStep::Frames(frames) => {
                        let d = i32::from(frames);
                        let (start, end) = match timing.mode {
                            TimingMode::Sequence => {
                                if rank != 0 {
                                    head += d;
                                }
                                head += 48;
                                (head - 48, head)
                            }
                            TimingMode::TrimIn => (d, 48),
                            TimingMode::TrimOut => (0, 48 - d),
                            TimingMode::MoveKeys => (d, d + 2),
                            _ => (d, d + 48),
                        };
                        (start, end, format!("{frames:+}f"))
                    }
                    TimingStep::Ease { incoming, outgoing } => {
                        ((-50. * incoming).round() as i32, (50. * outgoing).round() as i32, format!("{:.0}/{:.0}%", 100. * incoming, 100. * outgoing))
                    }
                    TimingStep::Transfer => (0, 48, if i == 0 { "source".into() } else { "copy".into() }),
                };
                labels.push(label);
                spans.push((i, a, b));
            }
            let lo = spans.iter().map(|s| s.1).min().unwrap_or(0).min(0);
            let hi = spans.iter().map(|s| s.2).max().unwrap_or(48).max(48);
            let screen = |v: i32| ((v - lo).clamp(0, hi - lo) as usize * w / (hi - lo) as usize).min(w - 1);
            for (i, a, b) in spans {
                let left = screen(a);
                let right = screen(b).max(left);
                let tint = if b <= a {
                    [250, 96, 80, 255]
                } else if timing.mode.transfer() && i == 0 {
                    [132, 225, 178, 255]
                } else {
                    [255, 204, 110, 255]
                };
                for y in (2 * i + 1) * h / 13..(2 * i + 2) * h / 13 {
                    preview[y * w + left..=y * w + right].fill(tint);
                    preview[y * w + screen(0)] = [120, 192, 255, 255];
                }
            }
            (preview.into_flattened(), format!("{} · six sample items · 48f spans · {}", timing.mode.label(), labels.join("  ")))
        }
        Settings::Motion(motion) => {
            let index = view.time.min(32);
            let mut preview = input.clone();
            if let Some(sim) = recipe.simulation {
                use craft_plugin_review::recipe::LayerPlane;
                let size = [w as f32, h as f32];
                let side = size[0].min(size[1]);
                let r = sim.layer_radius.ok_or("Use planar discs for Motion.")?;
                let y = (sim.floor - r - 0.48).min(-0.2);
                let positions: [[f32; 2]; 5] =
                    std::array::from_fn(|i| [0.5 * size[0] + (i as f32 - 2.0) * side * 0.18, 0.5 * size[1] + (y + 0.035 * i as f32) * side]);
                let tracks = motion.simulated_tracks(&sim, LayerPlane { size, positions: &positions }, recipe.field.as_ref(), cancelled)?;
                let floor = (0.5 * size[1] + sim.floor * side).round() as isize;
                if (0..h as isize).contains(&floor) {
                    preview[floor as usize * w..(floor as usize + 1) * w].fill([140, 170, 195, 255]);
                }
                let radius = (r * side).max(1.0);
                for (i, track) in tracks.iter().enumerate() {
                    let [x, y, alpha] = track[index];
                    let cx = positions[i][0] + x * size[0];
                    let cy = positions[i][1] + y * size[1];
                    let ink = if i == 0 && sim.pin_first { [90., 213., 252.] } else { [255., 224., 148.] };
                    for row in (cy - radius).floor().max(0.) as usize..(cy + radius).ceil().min(size[1]) as usize {
                        if cancelled() {
                            return Err("Preview cancelled.".into());
                        }
                        for col in (cx - radius).floor().max(0.) as usize..(cx + radius).ceil().min(size[0]) as usize {
                            if (row as f32 + 0.5 - cy).powi(2) + (col as f32 + 0.5 - cx).powi(2) > radius * radius {
                                continue;
                            }
                            let p = &mut preview[row * w + col];
                            for c in 0..3 {
                                let old = f32::from(p[c]);
                                p[c] = (old + (ink[c] - old) * alpha).round() as u8;
                            }
                        }
                    }
                }
                (preview.into_flattened(), format!("Five disc pivots · pose {} of 33 · floor and contacts before entrance offsets", index + 1))
            } else {
                let tracks = motion.tracks(recipe.field.as_ref(), 5)?;
                for (i, track) in tracks.iter().enumerate() {
                    let [x, y, alpha] = track[index];
                    let left = ((0.2 + x) * w as f32).round() as isize;
                    let top = ((0.2 + i as f32 * 0.13 + y) * h as f32).round() as isize;
                    let length = w * (6 - i) / 10;
                    for row in top.max(0)..(top + (h / 15).max(1) as isize).min(h as isize) {
                        if cancelled() {
                            return Err("Preview cancelled.".into());
                        }
                        for col in left.max(0)..(left + length as isize).min(w as isize) {
                            let p = &mut preview[row as usize * w + col as usize];
                            for c in 0..3 {
                                let old = f32::from(p[c]);
                                p[c] = (old + ([255.0, 224.0, 148.0][c] - old) * alpha).round() as u8;
                            }
                        }
                    }
                }
                (preview.into_flattened(), format!("Five sample layers · pose {} of 33 · position and opacity", index + 1))
            }
        }
        Settings::Drift(mut drift) => {
            use craft_plugin_lab::swarm::player::{Player, Region};
            let [time, size, intensity] = *drift.motion(recipe.field.as_ref())?.get(view.time).ok_or("Choose a sample from 0 to 64.")?;
            drift.seconds = time;
            drift.size = size;
            drift.intensity = intensity;
            let mut frame = frame(&mut input, generated);
            let region = Region { width: w, origin: [0.0; 2], extent: [w as f32, h as f32], scale: 1.0 };
            Player::default().draw(drift, region, &mut frame, std::convert::identity, std::convert::identity)?;
            let after = frame.into_iter().flat_map(|p| p.map(|v| (v * 255.0).round() as u8)).collect();
            (after, format!("{} particles · {time:.2} s · linear channels clipped for display", drift.count))
        }
        Settings::Beacon { search, threshold, radius, intensity, color, streak, angle_degrees, ring } => {
            let mut style = beacon::LightStyle { color, radius, streak, ring };
            let at = if let Some(field) = recipe.field.as_ref() {
                let track = style.track(field)?;
                let at = *track.path.get(view.time).ok_or("Choose a motion sample from 0 to 64.")?;
                if let Some(styles) = &track.styles {
                    style = styles[view.time];
                }
                at
            } else {
                [0.3, 0.3, 1.0]
            };
            let anchor = ((at[0] * (w - 1) as f32).round() as usize, (at[1] * (h - 1) as f32).round() as usize);
            let mut frame = frame(&mut input, generated);
            if generated && search > 0 {
                frame[anchor.1 * w + anchor.0] = [1.0; 4];
                input[anchor.1 * w + anchor.0] = [255; 4];
            }
            let beacon::LightStyle { color, radius, streak, ring } = style;
            let flare =
                Flare { search, threshold, radius, intensity: intensity * at[2], color, streak, angle_radians: angle_degrees.to_radians(), ring };
            let (x, y) = if view.paint && recipe.brushes.is_some() {
                let labels = pack(&recipe)?;
                let brush = labels.brushes().get(view.brush).ok_or("Choose an available brush.")?;
                let extent = [w as f64, h as f64];
                let mut holdout = beacon::Holdout::new(extent).map_err(describe)?;
                let center = [holdout.mask().width() as f32 * 0.5, holdout.mask().height() as f32 * 0.5];
                let line = [-0.55, 0.55].map(|dy| StrokePoint { x: center[0], y: center[1] * (1.0 + dy), pressure: view.pressure });
                holdout.stroke(brush, &line).map_err(describe)?;
                let sample = holdout.projection([0.0; 2], extent).map_err(describe)?;
                flare.apply_projected(w, &mut frame, anchor, sample, std::convert::identity, std::convert::identity)
            } else {
                flare.apply(w, &mut frame, None, anchor)
            }
            .map_err(describe)?;
            let after = frame.into_iter().flat_map(|p| p.map(|v| (v * 255.0).round() as u8)).collect();
            (after, format!("Light at {x}, {y} · linear channels clipped for display"))
        }
        Settings::Pulse { .. } | Settings::Formation(_) | Settings::Dialogue { .. } => return Err("Choose the appropriate sample.".into()),
    };
    if after.len() != input.len() * 4 {
        return Err("Unexpected preview dimensions.".into());
    }
    Ok(Output::Picture { size, before: input.into_flattened(), after, caption })
}

#[cfg(test)]
mod tests {
    use super::*;
    use craft_plugin_review::{Draft, Template};

    #[test]
    fn inspection_changes_only_the_private_preview() {
        let draft = Template::named("Firelight").unwrap().create("org.example.inspect").unwrap();
        let original = draft.source().unwrap();
        let stop = AtomicBool::new(false);
        let picture = |through| {
            let view = View { through, ..View::default() };
            let Output::Picture { after, caption, .. } = render(draft.recipe().unwrap(), view, None, &stop).unwrap() else { panic!() };
            (after, caption)
        };
        let (full, _) = picture(None);
        let (first, caption) = picture(Some(1));
        assert!(first != full);
        assert!(caption.contains("1 of 2"));
        assert!(picture(Some(2)).0 == full);
        assert_eq!(original, draft.source().unwrap());
        let stack = draft.recipe().unwrap().optics.unwrap().bind(None, 1., 1., 0.6).unwrap();
        assert!(stack.clone().preview_through(0).is_err());
        assert!(stack.clone().preview_through(3).is_err());
        let one = stack.clone().preview_through(1).unwrap();
        assert_eq!(one.passes(), &stack.passes()[..1]);
        assert_eq!(one.strength(), 0.6);
    }

    #[test]
    fn every_template_renders_from_its_defaults() {
        let stop = AtomicBool::new(false);
        for template in Template::ALL {
            let draft = template.create("org.example.preview").unwrap();
            let output = render(draft.recipe().unwrap(), View::default(), None, &stop).unwrap_or_else(|e| panic!("{}: {e}", template.name));
            match output {
                Output::Picture { size, before, after, .. } => {
                    assert_eq!(before.len(), after.len(), "{}", template.name);
                    if template.showcase.is_some() {
                        assert!(before != after, "{} has no visible effect on its default sample", template.name);
                    }
                    assert_eq!(after.len(), size[0] * size[1] * 4, "{}", template.name);
                }
                Output::Scene(rgb) => assert!(!rgb.is_empty()),
                Output::Shots { levels, .. } => assert!(!levels.is_empty()),
                Output::Exposure { values, .. } => assert!(!values.is_empty()),
            }
        }
    }

    #[cfg(feature = "gpu-preview")]
    #[test]
    fn grain_and_lens_keep_signed_colors_and_alpha_on_odd_tiles() {
        use craft_plugin_lab::optics::{Optics, Pass, Primaries};
        let lens = Pass::Lens { bend: 0.31, fringe: 0.23, shade: 0.43 };
        let grain = Pass::Grain { amount: 0.04, chroma: 0.82, cell: 3, seed: u32::MAX };
        let contour = |alpha_edges, vertical| Pass::Contour {
            threshold: 0.05,
            softness: 0.81,
            gain: 1.3,
            colors: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
            background: 0.18,
            alpha_edges,
            vertical,
        };
        for passes in [vec![lens], vec![grain], vec![grain, lens], vec![contour(false, false)], vec![contour(true, true)]] {
            let stack = Optics { version: 6, passes }.bind(None, 1., 1., 0.75).unwrap();
            for scale in [1., 0.125] {
                let compare = craft_pixel_gpu::Gpu::comparison();
                let source = |i: usize| {
                    let a = (i % 5) as f32 * 0.25;
                    [a * (i % 13) as f32, a * 0.4, -a, a]
                };
                let expected = stack.render(113, 79, scale, Primaries::Rec2020, source, || false).unwrap();
                let actual = stack.render_checked([113, 79], scale, Primaries::Rec2020, source, || false, Some(&compare)).unwrap();
                assert!(expected == actual);
                for (i, p) in actual.iter().enumerate() {
                    assert_eq!(p[3], source(i)[3]);
                }
                eprintln!("{:?} at {scale} · {}", stack.passes(), compare.report());
            }
        }
    }

    #[cfg(feature = "gpu-preview")]
    #[test]
    fn reduced_scanlines_share_the_native_pixel_grid() {
        use craft_plugin_lab::optics::{Optics, Pass, Primaries};
        let plan = Optics { version: 1, passes: vec![Pass::Crt { pitch: 5, scan: 0.55, grille: 0.28, split: 3 }] };
        let stack = plan.bind(None, 1.0, 1.0, 1.0).unwrap();
        let source = |i: usize| [(i % 23) as f32 / 12.0, 0.2, 1.1, 1.0];
        for scale in [1.0, 0.5, 0.375, 0.2, 0.1] {
            let compare = craft_pixel_gpu::Gpu::comparison();
            let expected = stack.render(131, 79, scale, Primaries::Rec709, source, || false).unwrap();
            let result = stack.render_checked([131, 79], scale, Primaries::Rec709, source, || false, Some(&compare)).unwrap();
            assert!(expected == result);
            eprintln!("CRT at {scale} · {}", compare.report());
        }
    }

    #[cfg(feature = "gpu-preview")]
    #[test]
    fn gpu_requests_preserve_the_cpu_sample() {
        let stop = AtomicBool::new(false);
        for name in [
            "TraceLight",
            "NeonWeave",
            "Cutline",
            "Porthole",
            "SilverDust",
            "Glasshouse",
            "Darkroom",
            "Aureole",
            "Firelight",
            "Radiance",
            "Twilight",
            "Telecast",
            "Monitor",
            "Afterlight",
            "Etch",
            "Scanline",
            "Chisel",
            "Nightwire",
            "Harbor",
            "Chromapath",
            "ColorDeck",
            "Prism",
            "Portal",
            "Trio",
        ] {
            let draft = Template::named(name).unwrap().create("org.example.compare").unwrap();
            let preview = |gpu| {
                let view = View { gpu, ..View::default() };
                let Output::Picture { after, caption, .. } = render(draft.recipe().unwrap(), view, None, &stop).unwrap() else {
                    panic!("{name} needs a picture");
                };
                if gpu {
                    eprintln!("{name} {caption}");
                }
                after
            };
            assert!(preview(false) == preview(true), "{name}");
        }
    }

    #[cfg(feature = "gpu-preview")]
    #[test]
    fn wide_field_uses_selection_pixels_and_matches_the_cpu_result() {
        let mut draft = Template::named("ColorDeck").unwrap().create("org.example.raster").unwrap();
        draft.settings = Settings::Portrait { radius: 2, detail_gain: 1., tone_gain: 1. };
        let recipe = draft.recipe().unwrap();
        assert!(recipe.field.as_ref().unwrap().nodes.len() > 64);
        let stop = AtomicBool::new(false);
        let picture = |gpu| {
            let Output::Picture { after, caption, .. } = render(draft.recipe().unwrap(), View { gpu, ..View::default() }, None, &stop).unwrap()
            else {
                panic!()
            };
            eprintln!("Wide selection {caption}");
            after
        };
        assert!(picture(false) == picture(true));
    }

    #[test]
    fn pulse_panel_selects_isolated_dark_or_bright_frames() {
        use craft_plugin_lab::pulse::{Pulse, Reading};
        let mut draft = Draft::read(include_bytes!("../../examples/workflows/DipGuard.json")).unwrap();
        assert_eq!(draft.recipe().unwrap().pack().unwrap(), include_bytes!("../../examples/workflows/DipGuard.craftplugin").as_slice());
        let gray = |v| Reading::measure_signals(8, 6, &[v, v, v, 1.0].repeat(48)).unwrap();
        for (mode, correct_dip, correct_peak) in [(0., true, false), (1., false, true), (2., true, true)] {
            draft.set_default(0, mode).unwrap();
            let recipe = draft.recipe().unwrap();
            let Settings::Pulse { radius, max_stops, cut, strength } = recipe.settings else { panic!() };
            let renderer = Pulse { radius, max_stops, cut, strength };
            for (test, enabled) in [(0.15, correct_dip), (0.35, correct_peak)] {
                let mut readings = [gray(0.25); 9];
                readings[4] = gray(test);
                let curve = renderer.correct(&readings, recipe.field.as_ref()).unwrap();
                assert_eq!(curve.stops[4].abs() > 0.001, enabled);
                assert!(curve.stops.iter().enumerate().all(|(i, v)| i == 4 || *v == 0.));
            }
        }
    }

    #[test]
    fn music_follows_the_author_choice_without_changing_the_camera_rule() {
        let mut draft = Draft::read(include_bytes!("../../examples/workflows/HostBed.json")).unwrap();
        assert_eq!(draft.recipe().unwrap().pack().unwrap(), include_bytes!("../../examples/workflows/HostBed.craftplugin").as_slice());
        let mut sample = |mode| {
            draft.set_default(2, mode).unwrap();
            let Output::Shots { cuts, volume: Some(keys), .. } =
                render(draft.recipe().unwrap(), View::default(), None, &AtomicBool::new(false)).unwrap()
            else {
                panic!()
            };
            (cuts, keys.into_iter().map(|k| (k.sample, k.reduction_db.to_bits())).collect::<Vec<_>>())
        };
        let (both, a) = sample(0.);
        let (host, b) = sample(1.);
        assert_eq!(both, host);
        assert_ne!(a, b);
    }
}
