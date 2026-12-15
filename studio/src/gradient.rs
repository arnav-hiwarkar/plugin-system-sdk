use craft_plugin_review::{Block, ColorControl, Gradient, GradientInput, Interpolation, Stop, glow::MAX_PACKAGE_BYTES, reference::Reference};
use eframe::egui::{self, Color32, Rect, Sense, Stroke, Ui, pos2, vec2};

pub struct Pad {
    operation: Reference,
    original: Vec<Block>,
    stops: Vec<Stop>,
    mode: Interpolation,
    input: GradientInput,
    selected: usize,
    fresh: bool,
    notice: Option<Result<String, String>>,
    strip_colors: Option<Result<Gradient, String>>,
}

impl Pad {
    pub fn open(operation: Reference, blocks: &[Block]) -> Result<Self, String> {
        let existing = Gradient::recover(operation, blocks);
        let fresh = existing.is_none();
        let (gradient, input) = match existing {
            Some(value) => value,
            None => (Gradient::starter()?, GradientInput::Automatic),
        };
        Ok(Self {
            operation,
            original: blocks.to_vec(),
            mode: gradient.interpolation(),
            stops: gradient.stops().to_vec(),
            input,
            selected: 0,
            fresh,
            notice: None,
            strip_colors: Some(Ok(gradient)),
        })
    }

    pub fn replaces_program(&self) -> bool {
        self.fresh && !matches!(self.operation, Reference::Beacon | Reference::Formation)
    }

    fn palette(&self) -> Result<Gradient, String> {
        Gradient::new(self.mode, self.stops.clone())
    }

    pub fn blocks(&self) -> Result<Vec<Block>, String> {
        self.palette()?.blocks(self.operation, &self.original, self.input)
    }

    fn load(&mut self) -> Result<bool, String> {
        let Some(path) = rfd::FileDialog::new().add_filter("Gradient, recipe or package", &["json", "craftplugin"]).pick_file() else {
            return Ok(false);
        };
        let data = craft_ext::bounded(&path, MAX_PACKAGE_BYTES).map_err(|e| e.to_string())?;
        let gradient = if data.starts_with(b"PK") || path.file_name().is_some_and(|n| n.to_string_lossy().ends_with(".craftplugin")) {
            Gradient::extract(&data)?.0
        } else {
            Gradient::read(&data).or_else(|file_error| Gradient::extract(&data).map(|v| v.0).map_err(|e| format!("{file_error} {e}")))?
        };
        self.stops = gradient.stops().to_vec();
        self.mode = gradient.interpolation();
        self.selected = 0;
        Ok(true)
    }

    fn save(&self) -> Result<Option<String>, String> {
        let bytes = self.palette()?.source()?;
        let Some(path) = rfd::FileDialog::new().add_filter("Gradient", &["json"]).set_file_name("Colors.gradient.json").save_file() else {
            return Ok(None);
        };
        if !path.extension().is_some_and(|x| x.eq_ignore_ascii_case("json")) {
            return Err("Choose a filename ending in .json.".into());
        }
        craft_ext::publish(&path, &bytes, false).map_err(|e| e.to_string())?;
        Ok(Some(format!("Saved colors to {}", path.display())))
    }

    fn interior(&self) -> bool {
        self.selected > 0 && self.selected + 1 < self.stops.len()
    }

    fn bounds(&self) -> Option<(f32, f32)> {
        if !self.interior() {
            return None;
        }
        let low = self.stops[self.selected - 1].at + Gradient::MIN_GAP;
        let high = self.stops[self.selected + 1].at - Gradient::MIN_GAP;
        (low < high).then_some((low, high))
    }

    fn insert(&mut self, t: f32, gradient: &Gradient) -> bool {
        let index = self.stops.partition_point(|s| s.at < t);
        if self.stops.len() >= Gradient::MAX_STOPS
            || index == 0
            || index == self.stops.len()
            || t - self.stops[index - 1].at < Gradient::MIN_GAP
            || self.stops[index].at - t < Gradient::MIN_GAP
        {
            return false;
        }
        self.stops.insert(index, Stop { at: t, rgb: gradient.sample(t), label: None });
        self.selected = index;
        true
    }

    fn strip(&mut self, ui: &mut Ui, gradient: &Gradient, time: f32) -> bool {
        let (bounds, response) = ui.allocate_exact_size(vec2(ui.available_width(), 72.0), Sense::click_and_drag());
        let rect = bounds.shrink2(vec2(10.0, 14.0));
        if rect.width() <= 0.0 {
            return false;
        }
        let painter = ui.painter_at(bounds);
        let x = |t: f32| rect.left() + t * rect.width();
        let rgb = |p: [f32; 3]| {
            let [r, g, b] = p.map(|v| (v * 255.0).round() as u8);
            Color32::from_rgb(r, g, b)
        };
        let width = rect.width().ceil().clamp(32.0, 256.0) as usize;
        for i in 0..width {
            let t = i as f32 / width as f32;
            let right = x((i + 1) as f32 / width as f32);
            painter.rect_filled(Rect::from_min_max(pos2(x(t), rect.top()), pos2(right + 0.5, rect.bottom())), 0.0, rgb(gradient.sample(t)));
        }
        if self.operation == Reference::Beacon {
            let marker = x(time.clamp(0.0, 1.0));
            painter.line_segment([pos2(marker, rect.top() - 6.0), pos2(marker, rect.bottom())], Stroke::new(1.5, ui.visuals().text_color()));
        }
        for (i, stop) in self.stops.iter().enumerate() {
            let center = pos2(x(stop.at), rect.bottom());
            painter.circle_filled(center, 7.0, rgb(stop.rgb));
            painter.circle_stroke(center, 7.0, Stroke::new(1.5, Color32::WHITE));
            painter.circle_stroke(center, 8.0, Stroke::new(1.0, Color32::BLACK));
            if self.selected == i {
                painter.circle_stroke(center, 10.0, Stroke::new(2.0, ui.visuals().selection.stroke.color));
            }
        }
        let unit = |px: f32| ((px - rect.left()) / rect.width()).clamp(0.0, 1.0);
        if response.double_clicked()
            && let Some(p) = response.interact_pointer_pos()
        {
            return self.insert(unit(p.x), gradient);
        }
        if (response.drag_started() || response.clicked())
            && let Some(p) = ui.input(|i| i.pointer.press_origin()).or_else(|| response.interact_pointer_pos())
        {
            let distance = |i: usize| (x(self.stops[i].at) - p.x).abs();
            if let Some(index) = (0..self.stops.len()).min_by(|&a, &b| distance(a).total_cmp(&distance(b))) {
                self.selected = index;
            }
        }
        if response.dragged()
            && let Some((lo, hi)) = self.bounds()
            && let Some(p) = response.interact_pointer_pos()
        {
            let t = unit(p.x).clamp(lo, hi);
            let old = std::mem::replace(&mut self.stops[self.selected].at, t);
            return old != t;
        }
        false
    }

    pub fn show(&mut self, ui: &mut Ui, time: f32) -> bool {
        ui.heading("Gradient");
        ui.weak(match self.operation {
            Reference::Beacon => "Tint follows layer time. The path and shape stay in place. Use a white light for the strip colors.",
            Reference::Formation => "Tint follows object order. Set the native start and end colors to white for the strip colors.",
            _ => "Keep program replaces the RGB program and controls. Cancel restores the original.",
        });
        let mut changed = std::mem::take(&mut self.fresh);
        if self.operation == Reference::Portrait {
            ui.horizontal_wrapped(|ui| {
                for (axis, label) in GradientInput::ALL.into_iter().zip(["Brightness", "Across", "Down", "Radius", "Detail"]) {
                    changed |= ui.selectable_value(&mut self.input, axis, label).changed();
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            for (mode, label) in [(Interpolation::Smooth, "Smooth"), (Interpolation::Linear, "Linear"), (Interpolation::Nearest, "Nearest")] {
                changed |= ui.selectable_value(&mut self.mode, mode, label).changed();
            }
        });
        ui.weak("Drag a stop to move it. Double-click the strip to add a color.");
        let palette = self.strip_colors.take().unwrap_or_else(|| self.palette());
        if let Ok(gradient) = &palette {
            changed |= self.strip(ui, gradient, time);
        }
        ui.horizontal_wrapped(|ui| {
            for i in 0..self.stops.len() {
                ui.selectable_value(&mut self.selected, i, format!("Stop {}", i + 1));
            }
        });
        if let Some((lo, hi)) = self.bounds() {
            changed |= ui.add(egui::Slider::new(&mut self.stops[self.selected].at, lo..=hi).text("Position").fixed_decimals(3)).changed();
        }
        let exposed = self.stops.iter().filter(|s| s.label.is_some()).count();
        let selected = &mut self.stops[self.selected];
        ui.horizontal(|ui| {
            changed |= ColorControl::edit(&mut selected.rgb, |rgb| ui.color_edit_button_srgb(rgb).changed());
            let mut editable = selected.label.is_some();
            if ui.add_enabled(editable || exposed < 4, egui::Checkbox::new(&mut editable, "Editor color picker")).changed() {
                selected.label = editable.then(|| format!("Color {}", self.selected + 1));
                changed = true;
            }
        });
        if let Some(name) = &mut selected.label {
            changed |= ui.add(egui::TextEdit::singleline(name).hint_text("Control label").char_limit(32)).changed();
        }
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(self.stops.len() < Gradient::MAX_STOPS && palette.is_ok(), egui::Button::new("Add stop")).clicked()
                && let Some(pair) = self.stops.windows(2).max_by(|a, b| (a[1].at - a[0].at).total_cmp(&(b[1].at - b[0].at)))
                && let Ok(gradient) = &palette
            {
                let t = (pair[0].at + pair[1].at) * 0.5;
                changed |= self.insert(t, gradient);
            }
            if ui.add_enabled(self.interior(), egui::Button::new("Remove stop")).clicked() {
                self.stops.remove(self.selected);
                changed = true;
            }
            if ui.button("Reverse").clicked() {
                self.stops.reverse();
                self.selected = self.stops.len() - 1 - self.selected;
                for s in &mut self.stops {
                    s.at = 1.0 - s.at;
                }
                changed = true;
            }
            if ui.button("Space evenly").clicked() {
                let last = (self.stops.len() - 1) as f32;
                for (i, s) in self.stops.iter_mut().enumerate() {
                    s.at = i as f32 / last;
                }
                changed = true;
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button("Load colors…").clicked() {
                match self.load() {
                    Ok(opened) => {
                        changed |= opened;
                        self.notice = None;
                    }
                    Err(e) => self.notice = Some(Err(e)),
                }
            }
            if ui.button("Save colors…").clicked() {
                self.notice = self.save().transpose();
            }
        });
        if let Some(note) = &self.notice {
            match note {
                Ok(message) => {
                    ui.weak(message.as_str());
                }
                Err(e) => {
                    ui.colored_label(ui.visuals().error_fg_color, e.as_str());
                }
            }
        }
        if !changed {
            self.strip_colors = Some(palette);
        }
        changed
    }
}
