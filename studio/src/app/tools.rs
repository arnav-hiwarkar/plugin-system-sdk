mod compose;
mod finish;
mod inspection;

use craft_ext::tool::{PRESETS, starter, target_line};
use craft_plugin_review::{
    Review,
    field::{audio::Stage, rig::Bend, surfaces::Surface},
    library::Descriptor,
    picture::Profile,
    tool::{Command, MAX_BYTES, SCHEMA_ID, Tool},
};
use eframe::egui::{self, Ui};
use rfd::FileDialog;
use std::path::Path;

fn voice() -> Result<Tool, String> {
    starter("audio", "studio.example.voice-lift")
}

fn inspect(tool: &Tool) -> Result<Descriptor, String> {
    let mut review = Review::default();
    review.import(&tool.pack()?)?;
    review.descriptor()
}

fn inspection(ui: &mut Ui, info: &Descriptor) {
    ui.strong(info.operation.as_str());
    ui.label(&info.detail);
    ui.label(info.contract.summary());
    for target in &info.targets {
        ui.label(target_line(target));
    }
    ui.label(format!("Permission · {}", info.permission));
    ui.monospace(format!("Package SHA-256 · {}", info.status.digest));
    ui.small("Off · Saving grants no access. Review the selection in the editor.");
}

enum Change {
    Back,
    Load(Box<Tool>),
    ReviewGraph(Box<compose::Import>),
    Convert(Box<Tool>),
}

struct Source {
    original: String,
    text: String,
}

pub(super) struct Designer {
    tool: Tool,
    report: inspection::Inspection,
    baseline: Option<Tool>,
    source: Option<Source>,
    pending: Option<Change>,
    notice: Option<Result<String, String>>,
}

impl Designer {
    pub(super) fn new() -> Self {
        match voice() {
            Ok(tool) => Self::from_tool(tool),
            Err(error) => {
                let matte = Tool {
                    schema: SCHEMA_ID.into(),
                    id: "studio.example.matte".into(),
                    title: "Matte".into(),
                    version: [1, 0, 0],
                    command: Command::Matte(Default::default()),
                };
                let mut designer = Self::from_tool(matte);
                designer.notice = Some(Err(format!("Cannot load Voice Lift. {error}")));
                designer
            }
        }
    }

    fn from_tool(tool: Tool) -> Self {
        Self { report: Default::default(), baseline: Some(tool.clone()), tool, source: None, pending: None, notice: None }
    }

    pub(super) fn dirty(&self) -> bool {
        self.baseline.as_ref() != Some(&self.tool) || self.source.as_ref().is_some_and(|s| s.text != s.original)
    }

    fn request(&mut self, change: Change) -> bool {
        if matches!(change, Change::ReviewGraph(_)) || self.dirty() {
            self.pending = Some(change);
            return false;
        }
        self.change(change)
    }

    fn answer(&mut self, proceed: bool) -> bool {
        let Some(change) = self.pending.take() else { return false };
        proceed && self.change(change)
    }

    fn change(&mut self, action: Change) -> bool {
        match action {
            Change::Back => true,
            Change::Load(tool) => {
                *self = Self::from_tool(*tool);
                false
            }
            Change::ReviewGraph(graph) => self.request(Change::Convert(Box::new(graph.tool))),
            Change::Convert(tool) => {
                *self = Self::from_tool(*tool);
                // The graph is the input. No editable Tool has been saved yet.
                self.baseline = None;
                false
            }
        }
    }

    fn edit_json(&mut self) -> Result<(), String> {
        let text = craft_ext::tool::draft_text(&self.tool)?;
        self.source = Some(Source { original: text.clone(), text });
        Ok(())
    }

    fn use_json(&mut self) -> Result<(), String> {
        let source = self.source.as_ref().ok_or("Open the JSON editor first.")?;
        let next = Tool::read(source.text.as_bytes())?;
        if std::mem::discriminant(&next.command) != std::mem::discriminant(&self.tool.command) {
            return Err("Start or open another tool to change the operation.".into());
        }
        inspect(&next)?;
        self.tool = next;
        self.source = None;
        Ok(())
    }

    fn save(&mut self, folder: &Path) -> Result<String, String> {
        if self.source.is_some() {
            return Err("Use or discard the JSON edits before saving.".into());
        }
        inspect(&self.tool)?;
        let receipt = craft_ext::tool::save(folder, &self.tool)?;
        self.baseline = Some(self.tool.clone());
        Ok(receipt)
    }

    fn load(&mut self, result: Result<Tool, String>) -> Option<Change> {
        match result {
            Ok(tool) => Some(Change::Load(Box::new(tool))),
            Err(error) => {
                self.notice = Some(Err(format!("Cannot open tool. {error}")));
                None
            }
        }
    }

    fn toolbar(&mut self, ui: &mut Ui) -> Option<Change> {
        if ui.button("Back to recipe").clicked() {
            return Some(Change::Back);
        }
        if ui.button("Open tool JSON…").clicked() {
            let path = FileDialog::new().add_filter("Tool source", &["json"]).pick_file()?;
            return self.load(craft_ext::bounded(&path, MAX_BYTES).map_err(|e| e.to_string()).and_then(|bytes| Tool::read(&bytes)));
        }
        if ui.button("Open operation graph…").clicked() {
            let path = FileDialog::new().add_filter("Operation graph", &["json"]).pick_file()?;
            match compose::Import::open(&path) {
                Ok(graph) => return Some(Change::ReviewGraph(Box::new(graph))),
                Err(error) => {
                    self.notice = Some(Err(format!("Cannot open operation graph. {error}")));
                    return None;
                }
            }
        }
        ui.label("New");
        if ui.button("Looping texture").clicked() {
            return self.load(starter("tile-motion", "studio.example.looping-texture"));
        }
        for preset in PRESETS {
            if ui.button(format!("{} · {}", preset.key, preset.example)).clicked() {
                return self.load(if preset.key == "finish" { finish::new_tool() } else { preset.load() });
            }
        }
        None
    }

    pub(super) fn show(&mut self, ui: &mut Ui) -> bool {
        ui.heading("Tool designer");
        if let Some(pending) = &self.pending {
            let (cancel, proceed) = if let Change::ReviewGraph(graph) = pending {
                graph.show(ui);
                ("Cancel import", "Convert to editable tool")
            } else {
                ui.label("Discard unsaved tool edits?");
                ("Keep editing", "Discard tool edits")
            };
            if ui.button(cancel).clicked() {
                return self.answer(false);
            } else if ui.button(proceed).clicked() {
                return self.answer(true);
            }
            return false;
        }
        if let Some(change) = ui.horizontal_wrapped(|ui| self.toolbar(ui)).inner {
            ui.ctx().request_repaint();
            return self.request(change);
        }
        ui.separator();
        if self.dirty() {
            ui.strong("Unsaved tool");
        }
        if let Some(source) = &mut self.source {
            let label = ui.label("Tool JSON · keep the same operation").id;
            if ui
                .add(
                    egui::TextEdit::multiline(&mut source.text)
                        .font(egui::TextStyle::Monospace)
                        .desired_rows(15)
                        .desired_width(ui.available_width())
                        .char_limit(MAX_BYTES),
                )
                .labelled_by(label)
                .changed()
            {
                self.notice = None;
            }
            if ui.button("Use JSON").clicked() {
                self.notice = self.use_json().err().map(Err);
            } else if ui.button("Discard JSON edits").clicked() {
                self.source = None;
                self.notice = None;
            }
        } else {
            let previous = self.tool.clone();
            if let Some(result) = fields(ui, &mut self.tool) {
                self.notice = Some(result);
            } else if previous != self.tool {
                self.notice = None;
            }
            if ui.button("Advanced JSON").clicked() {
                self.notice = self.edit_json().err().map(Err);
                return false;
            }
            ui.separator();
            match self.report.current(&self.tool) {
                Ok(info) => {
                    inspection(ui, info);
                    if ui.button("Save JSON and .craftplugin…").clicked()
                        && let Some(folder) = FileDialog::new().pick_folder()
                    {
                        self.notice = Some(self.save(&folder));
                    }
                }
                Err(error) => {
                    ui.colored_label(ui.visuals().error_fg_color, format!("Check the tool before saving. {error}"));
                }
            }
        }
        match &self.notice {
            Some(Ok(receipt)) => {
                ui.label(receipt.as_str());
            }
            Some(Err(error)) => {
                ui.colored_label(ui.visuals().error_fg_color, error.as_str());
            }
            None => {}
        }
        false
    }
}

fn delivery_fields(ui: &mut Ui, d: &mut craft_plugin_review::delivery::Delivery) {
    use craft_plugin_review::delivery::{Codec, Encoder, Signal};
    ui.horizontal_wrapped(|ui| {
        for (label, side) in [("Width ", &mut d.width), ("Height ", &mut d.height)] {
            ui.add(egui::DragValue::new(side).prefix(label).range(64..=4096).speed(2));
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.radio_value(&mut d.signal, Signal::Rec709, "Rec. 709");
        ui.radio_value(&mut d.signal, Signal::Rec2100Pq, "PQ");
        ui.radio_value(&mut d.signal, Signal::Rec2100Hlg, "HLG");
    });
    if d.signal != Signal::Rec709 {
        d.codec = Codec::Hevc;
        d.encoder = Encoder::RequireHardware;
        ui.small("HDR requires a hardware HEVC Main 10 encoder.");
    } else {
        ui.horizontal_wrapped(|ui| {
            ui.radio_value(&mut d.codec, Codec::H264, "H.264");
            ui.radio_value(&mut d.codec, Codec::Hevc, "HEVC");
        });
        ui.horizontal_wrapped(|ui| {
            ui.radio_value(&mut d.encoder, Encoder::Software, "Software");
            ui.radio_value(&mut d.encoder, Encoder::PreferHardware, "Prefer hardware");
            ui.radio_value(&mut d.encoder, Encoder::RequireHardware, "Require hardware");
        });
    }
    ui.small("Use even dimensions. The editor asks you to choose a destination separately.");
}

fn adjustment_rows(ui: &mut Ui, rows: &mut Vec<craft_plugin_review::field::adjust::Curves>, minimum: usize) {
    let mut remove = None;
    for (i, curves) in rows.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            ui.strong(format!("Adjustment {}", i + 1));
            point_curves(ui, curves);
            if ui.small_button("Remove adjustment").clicked() {
                remove = Some(i);
            }
        });
    }
    if let Some(index) = remove {
        if rows.len() > minimum {
            rows.remove(index);
        } else {
            ui.label(format!("Keep at least {minimum} adjustments."));
        }
    }
    if rows.len() < 4 && ui.button("Add adjustment").clicked() {
        rows.push(Default::default());
    }
}

fn spectrum_fields(ui: &mut Ui, s: &mut craft_plugin_review::field::spectrum::Spectrum) {
    use craft_plugin_review::field::spectrum::{Band, Hum, NoisePrint};
    let mut hum = s.hum.is_some();
    if ui.checkbox(&mut hum, "Reduce mains hum").changed() {
        s.hum = hum.then_some(Hum { hz: 50.0, harmonics: 3, reduction_db: 18.0 });
    }
    if let Some(h) = &mut s.hum {
        ui.add(egui::Slider::new(&mut h.hz, 40.0..=70.0).text("Mains frequency (Hz)"));
        ui.add(egui::Slider::new(&mut h.harmonics, 1..=16).text("Harmonics"));
        ui.add(egui::Slider::new(&mut h.reduction_db, 0.1..=60.0).text("Hum reduction (dB)"));
    }
    let mut noise = s.noise_print.is_some();
    if ui.checkbox(&mut noise, "Learn room noise from the approved clip").changed() {
        s.noise_print = noise.then_some(NoisePrint { start_ms: 0, end_ms: 500, reduction_db: 9.0 });
    }
    if let Some(p) = &mut s.noise_print {
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut p.start_ms).prefix("Start ").suffix(" ms"));
            ui.add(egui::DragValue::new(&mut p.end_ms).prefix("End ").suffix(" ms"));
        });
        ui.add(egui::Slider::new(&mut p.reduction_db, 0.1..=60.0).text("Noise reduction (dB)"));
    }
    let mut remove = None;
    for (i, b) in s.bands.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::DragValue::new(&mut b.low_hz).range(0.0..=96000.0).prefix("From ").suffix(" Hz"));
                ui.add(egui::DragValue::new(&mut b.high_hz).range(0.0..=96000.0).prefix("To ").suffix(" Hz"));
                if ui.small_button("Remove band").clicked() {
                    remove = Some(i);
                }
            });
            ui.add(egui::Slider::new(&mut b.reduction_db, 0.1..=60.0).text("Band reduction (dB)"));
        });
    }
    if let Some(i) = remove {
        s.bands.remove(i);
    }
    if s.bands.len() < 32 && ui.button("Add band").clicked() {
        s.bands.push(Band { low_hz: 3000.0, high_hz: 3600.0, reduction_db: 6.0 });
    }
}

fn point_curves(ui: &mut Ui, curves: &mut craft_plugin_review::field::adjust::Curves) {
    use craft_plugin_review::field::adjust::{Channel, MAX_POINTS};
    for channel in Channel::ALL {
        ui.collapsing(format!("{channel:?} curve"), |ui| {
            let points = curves.points(channel).to_vec();
            let mut remove = None;
            for (index, &point) in points.iter().enumerate() {
                ui.horizontal(|ui| {
                    let mut pair = point;
                    let lower = if index > 0 { points[index - 1][0] + 1 } else { 0 };
                    let upper = points.get(index + 1).map_or(255, |next| next[0] - 1);
                    ui.add(egui::DragValue::new(&mut pair[0]).range(lower..=upper).prefix("In "));
                    ui.add(egui::DragValue::new(&mut pair[1]).range(0..=255).prefix("Out "));
                    if pair != point {
                        if let Err(reason) = curves.set_control(channel, index, pair) {
                            ui.label(reason);
                        }
                    }
                    if ui.add_enabled(points.len() > 2, egui::Button::new("Remove")).clicked() {
                        remove = Some(index);
                    }
                });
            }
            if let Some(index) = remove {
                if let Err(reason) = curves.remove(channel, index) {
                    ui.label(reason);
                }
            } else if points.len() < MAX_POINTS && ui.button("Split widest interval").clicked() {
                if let Some(span) = curves.points(channel).windows(2).max_by_key(|p| p[1][0] - p[0][0]) {
                    let point = [span[0][0].midpoint(span[1][0]), span[0][1].midpoint(span[1][1])];
                    if let Err(reason) = curves.insert(channel, point) {
                        ui.label(reason);
                    }
                }
            }
        });
    }
}

fn filter_fields(ui: &mut Ui, f: &mut craft_plugin_review::field::filters::Filter) {
    use craft_plugin_review::field::filters::{Direction, Filter};
    match f {
        Filter::ChromaKey { screen, tolerance, softness, refine, despill } => {
            ui.horizontal(|ui| {
                ui.label("Screen color");
                ui.color_edit_button_rgb(screen);
            });
            ui.add(egui::Slider::new(tolerance, 0.0..=0.999).text("Tolerance"));
            ui.add(egui::Slider::new(softness, 0.001..=(1.0 - *tolerance).max(0.001)).text("Softness"));
            ui.add(egui::Slider::new(refine, 0.0..=1.0).text("Edge refinement"));
            ui.add(egui::Slider::new(despill, 0.0..=1.0).text("Spill suppression"));
        }
        Filter::PixelSort { direction, luminance, max_run } => {
            ui.horizontal_wrapped(|ui| {
                for d in [Direction::Right, Direction::Left, Direction::Up, Direction::Down] {
                    ui.radio_value(direction, d, format!("{d:?}"));
                }
            });
            ui.add(egui::Slider::new(max_run, 2..=1024).text("Run limit (px)"));
            for (label, v) in ["Dark limit ", "Bright limit "].into_iter().zip(luminance) {
                ui.add(egui::DragValue::new(v).speed(0.01).prefix(label));
            }
        }
    }
}

fn retouch_fields(ui: &mut Ui, r: &mut craft_plugin_review::field::retouch::Retouch) {
    ui.add(egui::Slider::new(&mut r.detail_radius, 1..=r.tone_radius - 1).text("Detail radius (px)"));
    ui.add(egui::Slider::new(&mut r.tone_radius, r.detail_radius + 1..=256).text("Tone radius (px)"));
    ui.add(egui::Slider::new(&mut r.tone_smoothing, 0.0..=1.0).text("Tone smoothing"));
    ui.add(egui::Slider::new(&mut r.texture_gain, 0.0..=2.0).text("Texture gain"));
}
fn matte_fields(ui: &mut Ui, matte: &mut craft_plugin_review::field::matte::Matte) {
    ui.checkbox(&mut matte.invert, "Invert matte");

    let mut limited = matte.range.is_some();
    if ui.checkbox(&mut limited, "Use a tonal range").changed() {
        matte.range = limited.then_some([0.25, 0.75]);
        matte.falloff = 0.0;
    }
    if let Some([low, high]) = &mut matte.range {
        ui.add(egui::Slider::new(low, 0.0..=1.0).text("Lower bound"));
        ui.add(egui::Slider::new(high, 0.0..=1.0).text("Upper bound"));
        ui.add(egui::Slider::new(&mut matte.falloff, 0.0..=1.0).text("Falloff"));
    }
}
fn starter_lathe() -> Surface {
    Surface::Lathe { segments: 32, points: vec![[0.3, -0.5], [0.45, 0.0], [0.25, 0.5]], phase: 0.0 }
}

fn profile_fields(ui: &mut Ui, points: &mut Vec<[f32; 2]>) {
    ui.label("Profile · increasing heights from −1 to 1");
    let mut edit = None;
    for i in 0..points.len() {
        ui.horizontal_wrapped(|ui| {
            ui.label((i + 1).to_string());
            let [r, h] = &mut points[i];
            let radius = ui.label("Radius");
            ui.add(egui::DragValue::new(r).speed(0.001).range(0.01..=1.0)).labelled_by(radius.id);
            let height = ui.label("Height");
            ui.add(egui::DragValue::new(h).speed(0.001).range(-1.0..=1.0)).labelled_by(height.id);
            let mid = Surface::midpoint(points, i);
            if ui.add_enabled(mid.is_some(), egui::Button::new("Insert after")).clicked() {
                edit = Some((i, mid));
            }
            if ui.add_enabled(points.len() > 2, egui::Button::new("Remove")).clicked() {
                edit = Some((i, None));
            }
        });
    }
    match edit {
        Some((i, Some(point))) => points.insert(i + 1, point),
        Some((i, None)) => {
            points.remove(i);
        }
        None => {}
    }
}

fn fields(ui: &mut Ui, tool: &mut Tool) -> Option<Result<String, String>> {
    for (label, value) in [("Title", &mut tool.title), ("Package ID", &mut tool.id)] {
        let id = ui.label(label).id;
        ui.add(egui::TextEdit::singleline(value).desired_width(ui.available_width()).char_limit(MAX_BYTES)).labelled_by(id);
    }
    ui.small("Use your own package ID. Increase the version for revisions.");
    ui.horizontal_wrapped(|ui| {
        for (label, part) in ["Major", "Minor", "Patch"].into_iter().zip(&mut tool.version) {
            let id = ui.label(label).id;
            ui.add(egui::DragValue::new(part)).labelled_by(id);
        }
    });
    ui.separator();
    ui.strong(format!("{} defaults", tool.command.name()));
    match &mut tool.command {
        Command::Audio(chain) => {
            for (index, stage) in chain.stages.iter_mut().enumerate() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!("{}.", index + 1));
                    match stage {
                        Stage::Gain { db } => {
                            ui.add(egui::Slider::new(db, -96.0..=24.0).text("Gain (dB)"));
                        }
                        Stage::Clip { ceiling_db } => {
                            ui.add(egui::Slider::new(ceiling_db, -60.0..=0.0).text("Ceiling (dB)"));
                        }
                        Stage::HighPass { hz } => {
                            let id = ui.label("High pass (Hz)").id;
                            ui.add(egui::DragValue::new(hz)).labelled_by(id);
                        }
                        Stage::LowPass { hz } => {
                            let id = ui.label("Low pass (Hz)").id;
                            ui.add(egui::DragValue::new(hz)).labelled_by(id);
                        }
                        Stage::Compressor { threshold_db, ratio, attack_ms, release_ms } => {
                            ui.add(egui::Slider::new(threshold_db, -80.0..=0.0).text("Threshold (dB)"));
                            ui.add(egui::Slider::new(ratio, 1.0..=40.0).text("Ratio"));
                            ui.add(egui::Slider::new(attack_ms, 0.1..=500.0).text("Attack (ms)"));
                            ui.add(egui::Slider::new(release_ms, 1.0..=5000.0).text("Release (ms)"));
                        }
                        Stage::Echo { delay_ms, feedback, mix } => {
                            ui.add(egui::Slider::new(delay_ms, 1.0..=2000.0).text("Delay (ms)"));
                            ui.add(egui::Slider::new(feedback, -0.95..=0.95).text("Feedback"));
                            ui.add(egui::Slider::new(mix, 0.0..=1.0).text("Mix"));
                        }
                    }
                });
            }
        }
        Command::CutNotes { quiet: q, prefix } => {
            ui.label("Join marker prefix");
            ui.add(egui::TextEdit::singleline(prefix).char_limit(32));
            ui.weak("The editor reviews each marker separately.");

            ui.add(egui::Slider::new(&mut q.min_pause_ms, q.window_ms..=60_000).text("Minimum pause (ms)"));
            ui.add(egui::Slider::new(&mut q.after_ms, 0..=10_000).text("Keep after speech (ms)"));
            ui.add(egui::Slider::new(&mut q.before_ms, 0..=10_000).text("Keep before speech (ms)"));
        }
        Command::RemoveMarker { prefix } | Command::RemoveEmptyLayer { prefix } => {
            ui.label("Match names starting with");
            ui.add(egui::TextEdit::singleline(prefix).char_limit(32));
            ui.weak("Literal text only. The artist chooses one item and separately confirms removal. No bulk changes.");
        }
        Command::Inspect(r) => {
            ui.label("Read-only report for one approved canvas");
            ui.checkbox(&mut r.duplicate_names, "Flag duplicate names");
            ui.checkbox(&mut r.empty_names, "Flag unnamed items");
            ui.checkbox(&mut r.hidden, "Flag hidden or disabled items");
            ui.checkbox(&mut r.locked, "Flag locked items");
            ui.add(egui::Slider::new(&mut r.max_items, 0..=4096).text("Item target"));
            ui.horizontal_wrapped(|ui| {
                let label = ui.label("Pixel target").id;
                ui.add(egui::DragValue::new(&mut r.max_pixels).range(0..=1_000_000_000)).labelled_by(label);
                if ui.button("1080p").clicked() {
                    r.max_pixels = 1920 * 1080;
                }
                if ui.button("UHD").clicked() {
                    r.max_pixels = 3840 * 2160;
                }
                if ui.button("Reset rules").clicked() {
                    *r = Default::default();
                }
            });
            ui.weak("Zero skips that target. Reports never change the project.");
        }
        Command::Quiet(q) => {
            ui.add(egui::Slider::new(&mut q.min_pause_ms, q.window_ms..=60_000).text("Minimum pause (ms)"));
            ui.add(egui::Slider::new(&mut q.after_ms, 0..=10_000).text("Keep after speech (ms)"));
            ui.add(egui::Slider::new(&mut q.before_ms, 0..=10_000).text("Keep before speech (ms)"));
        }
        Command::Emitter(e) => {
            ui.add(egui::Slider::new(&mut e.drag, 0.0..=20.0).text("Drag"));
            for (label, value) in ["Horizontal velocity", "Vertical velocity"].into_iter().zip(&mut e.velocity) {
                ui.add(egui::Slider::new(value, -8.0..=8.0).text(label));
            }
        }
        Command::Retouch(r) => retouch_fields(ui, r),
        Command::Finish(f) => return finish::fields(ui, f),
        Command::Stroke { brush, style } => {
            ui.add(egui::Slider::new(&mut brush.radius, 0.5..=64.0).text("Brush radius (px)"));
            ui.add(egui::Slider::new(&mut brush.hardness, 0.0..=1.0).text("Hardness"));
            ui.add(egui::Slider::new(&mut brush.flow, 0.0..=1.0).text("Flow"));
            ui.add(egui::Slider::new(&mut style.pressure_curve, -1.0..=1.0).text("Pressure curve"));
            ui.add(egui::Slider::new(&mut style.tilt_flow, 0.0..=1.0).text("Tilt flow"));
            ui.add(egui::Slider::new(&mut style.scatter, 0.0..=1.0).text("Scatter"));
        }
        Command::Guides(g) => {
            ui.add(egui::Slider::new(&mut g.columns, 0..=1000).text("Columns"));
            ui.add(egui::Slider::new(&mut g.rows, 0..=1000).text("Rows"));
            for (label, count, gap) in [("Column gutter (px)", g.columns, &mut g.column_gutter_px), ("Row gutter (px)", g.rows, &mut g.row_gutter_px)]
            {
                if count < 2 {
                    *gap = 0.0;
                }
                ui.add_enabled(count >= 2, egui::DragValue::new(gap).range(0.0..=300_000.0).prefix(label).speed(0.5));
            }
        }
        Command::Shake(s) => {
            ui.add(egui::Slider::new(&mut s.frequency_hz, 0.1..=40.0).text("Frequency (Hz)"));
            for (label, offset) in ["X motion (px)", "Y motion (px)"].into_iter().zip(&mut s.translation_px) {
                ui.add(egui::Slider::new(offset, 0.0..=4096.0).text(label));
            }
            ui.add(egui::Slider::new(&mut s.rotation_deg, 0.0..=45.0).text("Rotation (°)"));
            ui.add(egui::Slider::new(&mut s.shutter_angle, 0.0..=360.0).text("Shutter (°)"));
        }
        Command::Mix(m) => {
            use craft_plugin_review::field::mix::Mode::*;
            ui.horizontal_wrapped(|ui| {
                for (mode, name) in [
                    (SourceOver, "Over"),
                    (Multiply, "Multiply"),
                    (Screen, "Screen"),
                    (Overlay, "Overlay"),
                    (Difference, "Difference"),
                    (Darken, "Darken"),
                    (Lighten, "Lighten"),
                    (Add, "Add"),
                ] {
                    ui.radio_value(&mut m.mode, mode, name);
                }
            });
            ui.add(egui::Slider::new(&mut m.strength, 0.0..=1.0).text("Strength"));
        }
        Command::Filter(f) => filter_fields(ui, f),
        Command::Curves(curves) => point_curves(ui, curves),
        Command::CurveStack(rows) => adjustment_rows(ui, rows, 1),
        Command::Develop(d) => {
            use craft_plugin_review::develop::Combine;
            ui.horizontal_wrapped(|ui| {
                for mode in [Combine::Add, Combine::Subtract, Combine::Intersect, Combine::Exclude] {
                    ui.radio_value(&mut d.blend, mode, format!("{mode:?}"));
                }
            });
            ui.checkbox(&mut d.invert, "Invert the combined coverage");
            adjustment_rows(ui, &mut d.adjustments, 1);
        }
        Command::Spectrum(s) => spectrum_fields(ui, s),
        Command::Duplicate { depth } => {
            ui.add(egui::Slider::new(depth, 1..=16).text("Copy depth"));
        }
        Command::CloneKeys { offset_frames } => {
            ui.add(egui::DragValue::new(offset_frames).range(-3600..=3600).suffix(" frames"));
            if *offset_frames == 0 {
                ui.label("Move the copies before or after the originals.");
            }
        }
        Command::Beats(beats) => {
            ui.add(egui::Slider::new(&mut beats.min_bpm, 40..=beats.max_bpm).text("Minimum BPM"));
            ui.add(egui::Slider::new(&mut beats.max_bpm, beats.min_bpm..=240).text("Maximum BPM"));
            ui.add(egui::Slider::new(&mut beats.onset.threshold, 0.001..=1.0).text("Attack threshold"));
            ui.add(egui::Slider::new(&mut beats.onset.spacing_ms, 20..=2000).text("Minimum spacing (ms)"));
        }
        Command::Place { fit } => {
            ui.checkbox(fit, "Fit artwork inside canvas");
        }
        Command::ReviewNotes { export } => {
            ui.radio_value(export, true, "Export sequence comments");
            ui.radio_value(export, false, "Import review comments");
        }
        Command::Fusion(f) => {
            for (label, ev) in ["Short EV", "Middle EV", "Long EV"].into_iter().zip(&mut f.ev) {
                ui.add(egui::Slider::new(ev, -16.0..=16.0).text(label));
            }
            ui.add(egui::Slider::new(&mut f.radius, 0..=16).text("Alignment search (px)"));
            for (label, offset) in ["Short offset", "Long offset"].into_iter().zip(&mut f.offsets) {
                ui.horizontal(|ui| {
                    ui.label(label);
                    for (axis, value) in ["X ", "Y "].into_iter().zip(offset) {
                        ui.add(egui::DragValue::new(value).prefix(axis).range(-4096..=4096));
                    }
                });
            }
            ui.add(egui::Slider::new(&mut f.deghost, 0.0..=1.0).text("Motion tolerance"));
        }
        Command::Match(m) => {
            ui.add(egui::Slider::new(&mut m.strength, 0.0..=1.0).text("Match strength"));
        }
        Command::Lighting { key, fill, rim, tint, gloss } => {
            for (label, value) in [("Key", key), ("Fill", fill), ("Rim", rim)] {
                ui.add(egui::Slider::new(value, 0.0..=300.0).text(label));
            }
            ui.horizontal(|ui| {
                ui.label("Material tint");
                ui.color_edit_button_rgb(tint);
            });
            ui.add(egui::Slider::new(gloss, 0.0..=100.0).text("Gloss"));
        }
        Command::Reveal(r) => {
            for (label, value) in [("Threshold", &mut r.threshold), ("Feather", &mut r.feather), ("Start", &mut r.start), ("End", &mut r.end)] {
                ui.add(egui::Slider::new(value, 0.0..=1.0).text(label));
            }
            ui.label("Starting points · normalized from top left");
            for (i, seed) in r.seeds.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.label((i + 1).to_string());
                    for (axis, v) in ["X ", "Y "].into_iter().zip(seed) {
                        ui.add(egui::DragValue::new(v).speed(0.005).range(0.0..=1.0).prefix(axis));
                    }
                });
            }
            ui.horizontal(|ui| {
                if ui.add_enabled(r.seeds.len() < 64, egui::Button::new("Add point")).clicked() {
                    r.seeds.push([0.5, 0.5]);
                }
                if ui.add_enabled(r.seeds.len() > 1, egui::Button::new("Remove last")).clicked() {
                    r.seeds.pop();
                }
            });
        }
        Command::Flow(flow) => {
            ui.add(egui::Slider::new(&mut flow.radius, 1..=8).text("Search radius (px)"));
            ui.add(egui::Slider::new(&mut flow.time, 0.0..=1.0).text("Fraction toward next frame"));
            ui.add(egui::Slider::new(&mut flow.shutter, 0.0..=1.0).text("Exposure (frames)"));
            ui.add(egui::Slider::new(&mut flow.min_speed, 0.0..=12.0).text("Minimum motion (px)"));
        }
        Command::Delivery(d) => delivery_fields(ui, d),
        Command::TileMotion(motion) => {
            ui.add(egui::Slider::new(&mut motion.frames, 2..=1800).text("Frames per loop"));
            for (axis, label) in ["Horizontal", "Vertical"].into_iter().enumerate() {
                ui.add(egui::Slider::new(&mut motion.period[axis], 8..=512).text(format!("{label} period (px)")));
                ui.add(egui::Slider::new(&mut motion.travel[axis], -8..=8).text(format!("{label} travel (tiles)")));
            }
            pattern_fields(ui, &mut motion.pattern);
        }
        Command::Pattern(pattern) => {
            pattern_fields(ui, pattern);
            ui.add(egui::Slider::new(&mut pattern.relief, 0.0..=1.0).text("Normal strength"));
        }
        Command::Surface(surface) => {
            ui.horizontal_wrapped(|ui| {
                if !matches!(surface, Surface::WaveSheet { .. }) && ui.button("Use wave sheet defaults").clicked() {
                    *surface = Surface::WaveSheet { cells: [48, 32], cycles: [3, 2], amplitude: 0.18, phase: 0.125 };
                }
                if !matches!(surface, Surface::TwistedRibbon { .. }) && ui.button("Use ribbon defaults").clicked() {
                    *surface = Surface::TwistedRibbon { cells: [48, 8], width: 0.35, twist: 0.5, phase: 0.0 };
                }
                let label = if matches!(surface, Surface::Lathe { .. }) { "Reset lathe defaults" } else { "Use lathe defaults" };
                if ui.button(label).clicked() {
                    *surface = starter_lathe();
                }
            });
            let phase = match surface {
                Surface::Lathe { segments, points, phase } => {
                    ui.add(egui::Slider::new(segments, 3..=255).text("Segments"));
                    profile_fields(ui, points);
                    phase
                }
                Surface::WaveSheet { amplitude, phase, .. } => {
                    ui.add(egui::Slider::new(amplitude, 0.0..=0.5).text("Wave amplitude"));
                    phase
                }
                Surface::TwistedRibbon { width, twist, cells, phase } => {
                    let limit = (f32::from(cells[0]) / 8.0).min(8.0);
                    ui.add(egui::Slider::new(width, 0.01..=1.0).text("Ribbon width"));
                    ui.add(egui::Slider::new(twist, -limit..=limit).text("Twist (turns)"));
                    phase
                }
            };
            ui.add(egui::Slider::new(phase, -1.0..=1.0).text("Phase (turns)"));
        }
        Command::Bodies(b) => {
            ui.add(egui::Slider::new(&mut b.bounce, 0.0..=1.0).text("Bounce"));
            ui.add(egui::Slider::new(&mut b.friction, 0.0..=1.0).text("Friction"));
        }
        Command::Restore(r) => {
            ui.add(egui::Slider::new(&mut r.strength, 0.0..=1.0).text("Repair strength"));
        }
        Command::Picture(picture) => {
            ui.radio_value(&mut picture.profile, Profile::Srgb, "sRGB");
            ui.radio_value(&mut picture.profile, Profile::Linear, "Linear");
            let id = ui.label("Maximum output bytes").id;
            ui.add(egui::DragValue::new(&mut picture.max_bytes).range(23..=83_886_102)).labelled_by(id);
        }
        Command::Captions { max_lines, offset_ms } => {
            ui.add(egui::Slider::new(max_lines, 1..=512).text("Maximum caption entries"));
            ui.add(egui::Slider::new(offset_ms, -60_000..=60_000).text("Offset (ms)"));
        }
        Command::Art { fit } => {
            ui.checkbox(fit, "Fit paths to destination");
        }
        Command::Track { radius, stabilize } => {
            ui.add(egui::Slider::new(radius, 1..=16).text("Search radius (px)"));
            ui.checkbox(stabilize, "Stabilize");
        }
        Command::Matte(matte) => {
            use craft_plugin_review::field::matte::Operation;
            ui.horizontal_wrapped(|ui| {
                for (value, label) in [
                    (Operation::CreateChannel, "New channel"),
                    (Operation::LoadSelection, "Selection"),
                    (Operation::ReplaceMask, "Replace mask"),
                    (Operation::AddMask, "Add"),
                    (Operation::SubtractMask, "Subtract"),
                    (Operation::IntersectMask, "Intersect"),
                ] {
                    ui.radio_value(&mut matte.operation, value, label);
                }
            });
            ui.checkbox(&mut matte.limit_to_selection, "Limit to current selection");
            matte_fields(ui, matte);
        }
        Command::Rig(rig) => {
            ui.horizontal_wrapped(|ui| {
                ui.radio_value(&mut rig.bend, Bend::Pole, "Follow pole");
                ui.radio_value(&mut rig.bend, Bend::Clockwise, "Clockwise");
                ui.radio_value(&mut rig.bend, Bend::Counterclockwise, "Counterclockwise");
            });
            for (label, value) in ["Target X offset (px)", "Target Y offset (px)"].into_iter().zip(&mut rig.target_offset) {
                let id = ui.label(label).id;
                ui.add(egui::DragValue::new(value).speed(0.1)).labelled_by(id);
            }
            if rig.bend == Bend::Pole {
                let id = ui.label("Pole deadband (px)").id;
                ui.add(egui::DragValue::new(&mut rig.pole_deadband).speed(0.1)).labelled_by(id);
            }
        }
        Command::Wipe(wipe) => {
            ui.add(egui::Slider::new(&mut wipe.softness, 0.000001..=1.0).text("Edge softness"));
            ui.add(egui::Slider::new(&mut wipe.slant, -1.0..=1.0).text("Slant"));
            ui.checkbox(&mut wipe.reverse, "Reverse direction");
        }
        Command::Markers(markers) => {
            ui.add(egui::Slider::new(&mut markers.threshold, 0.001..=1.0).text("Attack threshold"));
            ui.add(egui::Slider::new(&mut markers.spacing_ms, 20..=2000).text("Minimum spacing (ms)"));
        }
        _ => {
            ui.label("Use Advanced JSON for this tool’s defaults.");
        }
    }
    None
}

fn pattern_fields(ui: &mut Ui, pattern: &mut craft_plugin_review::field::pattern::Pattern) {
    let label = ui.label("Seed");
    ui.add(egui::DragValue::new(&mut pattern.seed)).labelled_by(label.id);
    ui.add(egui::Slider::new(&mut pattern.cells[0], 1..=256).text("Columns"));
    ui.add(egui::Slider::new(&mut pattern.cells[1], 1..=256).text("Rows"));
    ui.add(egui::Slider::new(&mut pattern.threshold, 0.0..=1.0).text("Cutout threshold"));
    ui.add(egui::Slider::new(&mut pattern.feather, 0.005..=0.5).text("Edge softness"));
    ui.add(egui::Slider::new(&mut pattern.detail, 0.0..=1.0).text("Detail"));

    for (name, color) in [("Low", &mut pattern.low_linear_srgba), ("High", &mut pattern.high_linear_srgba)] {
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("{name} (linear)"));
            for (channel, value) in ["R", "G", "B", "A"].into_iter().zip(color) {
                let label = ui.label(channel);
                ui.add(egui::DragValue::new(value).speed(0.005).range(0.0..=1.0)).labelled_by(label.id);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn lathe_uses_the_surface_authoring_and_package_path() {
        let mut tool = starter("surface", "org.example.profile").unwrap();
        tool.command = Command::Surface(starter_lathe());
        let mut designer = Designer::from_tool(tool.clone());
        designer.edit_json().unwrap();
        designer.use_json().unwrap();
        assert_eq!(designer.tool, tool);
        assert!(!inspect(&designer.tool).unwrap().status.enabled);
        let mut draft = serde_json::to_value(&tool).unwrap();
        draft["command"]["Surface"]["points"][1][1] = serde_json::json!(-0.5);
        designer.edit_json().unwrap();
        designer.source.as_mut().unwrap().text = draft.to_string();
        assert!(designer.use_json().is_err());
        assert_eq!(designer.tool, tool);
    }

    #[test]
    fn starters_survive_json_and_have_review_targets() {
        for preset in PRESETS {
            let tool = preset.load().unwrap();
            let mut designer = Designer::from_tool(tool.clone());
            designer.edit_json().unwrap();
            assert!(!designer.dirty());
            designer.use_json().unwrap();
            assert_eq!(designer.tool, tool);
            let info = inspect(&designer.tool).unwrap();
            assert!(!info.status.enabled);
            assert!(!info.targets.is_empty());
            assert!(!info.permission.is_empty());
        }
    }

    #[test]
    fn invalid_or_swapped_json_stays_dirty_and_preserves_controls() {
        let matte = starter("matte", "org.example.matte").unwrap();
        let rig = starter("rig", "org.example.rig").unwrap();
        let mut designer = Designer::from_tool(matte.clone());
        designer.edit_json().unwrap();
        let mut invalid = matte.clone();
        invalid.id.clear();
        for text in ["{".to_string(), serde_json::to_string(&invalid).unwrap(), serde_json::to_string(&rig).unwrap()] {
            designer.source.as_mut().unwrap().text = text.clone();
            assert!(designer.use_json().is_err());
            assert!(designer.dirty());
            assert_eq!(designer.source.as_ref().unwrap().text, text);
            assert_eq!(designer.tool, matte);
        }
        let mut edited = matte;
        edited.title = "Highlight Mask".into();
        designer.source.as_mut().unwrap().text = serde_json::to_string(&edited).unwrap();
        designer.use_json().unwrap();
        assert!(designer.dirty());
        assert_eq!(designer.tool, edited);
    }

    #[test]
    fn invalid_defaults_preserve_the_last_valid_tool_and_allow_correction() {
        for (key, pointer, invalid, valid) in [
            ("stroke", "/command/Stroke/style/scatter", serde_json::json!(1.5), serde_json::json!(0.75)),
            ("retouch", "/command/Retouch/tone_radius", serde_json::json!(1), serde_json::json!(20)),
            ("surface", "/command/Surface/amplitude", serde_json::json!(1.5), serde_json::json!(0.25)),
        ] {
            let original = starter(key, "org.example.demo").unwrap();
            let mut designer = Designer::from_tool(original.clone());
            designer.edit_json().unwrap();
            let mut draft = serde_json::to_value(&original).unwrap();
            *draft.pointer_mut(pointer).unwrap() = invalid;
            designer.source.as_mut().unwrap().text = draft.to_string();
            assert!(designer.use_json().is_err());
            assert_eq!(designer.tool, original);
            assert!(designer.dirty());
            *draft.pointer_mut(pointer).unwrap() = valid;
            designer.source.as_mut().unwrap().text = draft.to_string();
            designer.use_json().unwrap();
            assert_ne!(designer.tool, original);
            assert!(!inspect(&designer.tool).unwrap().status.enabled);
        }
    }

    #[test]
    fn only_successful_pair_save_clears_dirty_state() {
        let mut designer = Designer::from_tool(voice().unwrap());
        let folder = std::env::temp_dir().join(format!(
            "studio-tool-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        fs::create_dir(&folder).unwrap();
        designer.tool.title = "Speech".into();
        assert!(designer.dirty());
        designer.save(&folder).unwrap();
        assert!(!designer.dirty());
        let json = folder.join(format!("{}.json", designer.tool.id));
        let package = folder.join(format!("{}.craftplugin", designer.tool.id));
        designer.tool.title.push_str(" revised");
        assert!(designer.save(&folder).is_err());
        assert!(designer.dirty());
        let baseline = designer.baseline.as_ref().unwrap();
        assert_eq!(&Tool::read(&fs::read(&json).unwrap()).unwrap(), baseline);
        assert_eq!(fs::read(&package).unwrap(), baseline.pack().unwrap());
        fs::remove_file(json).unwrap();
        fs::remove_file(package).unwrap();
        fs::remove_dir(folder).unwrap();
    }
}
