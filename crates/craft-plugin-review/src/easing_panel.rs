/// Edit a craft_field easing Curve with the host's egui. Returns true on a curve change.
/// Use a stable unique id per editor and selection.
#[macro_export]
macro_rules! easing_panel {
    ($ui:expr, $id:expr, $curve:expr $(,)?) => {{
        fn show(ui: &mut egui::Ui, id: egui::Id, curve: &mut $crate::easing::Curve) -> bool {
            use egui::{Key, PointerButton, Sense, Stroke, WidgetInfo, vec2};
            use $crate::easing::{Curve, Point, Side};
            let original = *curve;
            let (mut side, mut snap) = ui.data(|d| d.get_temp::<(Side, bool)>(id)).unwrap_or_default();
            let width = ui.available_width().clamp(48.0, 420.0);
            let (_, rect) = ui.allocate_space(vec2(width, width.clamp(144.0, 240.0)));
            let mut response = ui.interact(rect, id, Sense::click_and_drag());
            let enabled = response.enabled() && ui.is_visible();
            let plot = rect.shrink(13.0);
            let at = |p: Point| plot.min + vec2(p.time as f32 * plot.width(), (1.5 - p.progress) as f32 * plot.height() * 0.5);
            let primary = PointerButton::Primary;
            type Grab = (egui::Pos2, Point);
            let drag = id.with("drag");
            let mut grab = ui.data(|d| d.get_temp::<Grab>(drag));
            let mut proposed = None;
            if enabled {
                let pressed = response.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed());
                if pressed || response.clicked_by(primary) {
                    response.request_focus();
                    grab = None;
                    if let Some(cursor) = response.interact_pointer_pos().filter(|p| p.is_finite()) {
                        let distance = |s| cursor.distance(at(curve.point(s)));
                        if distance(side.other()) < distance(side) {
                            side = side.other();
                        }
                        if pressed && distance(side) <= 12.0 {
                            grab = Some((cursor, curve.point(side)));
                        }
                    }
                }
                if let Some((start, p)) = grab
                    && (response.dragged_by(primary) || response.drag_stopped_by(primary))
                    && let Some(cursor) = response.interact_pointer_pos().filter(|p| p.is_finite())
                {
                    let delta = cursor - start;
                    let target = Point {
                        time: (p.time + f64::from(delta.x / plot.width())).clamp(0.001, 0.999),
                        progress: (p.progress - f64::from(2.0 * delta.y / plot.height())).clamp(-0.5, 1.5),
                    };
                    proposed = Some(curve.with_point(side, target, snap));
                }
                if response.has_focus() {
                    ui.memory_mut(|m| {
                        m.set_focus_lock_filter(id, egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() })
                    });
                    if grab.is_none() {
                        ui.ctx().input_mut(|i| {
                            let mods = i.modifiers;
                            if mods.alt || mods.command || mods.ctrl || mods.mac_cmd {
                                return;
                            }
                            if i.consume_key(mods, Key::Space) {
                                side = side.other();
                            }
                            let step = if mods.shift {
                                0.001
                            } else if snap {
                                0.05
                            } else {
                                0.01
                            };
                            let mut count = |key| i.count_and_consume_key(mods, key) as f64;
                            let dx = count(Key::ArrowRight) - count(Key::ArrowLeft);
                            let dy = count(Key::ArrowUp) - count(Key::ArrowDown);
                            if dx != 0.0 || dy != 0.0 {
                                let p = curve.point(side);
                                let target = Point { time: p.time + dx * step, progress: p.progress + dy * step };
                                proposed = Some(curve.with_point(side, target, snap && !mods.shift));
                            }
                        });
                    }
                }
            }
            ui.data_mut(|d| {
                if enabled
                    && response.is_pointer_button_down_on()
                    && let Some(start) = grab
                {
                    d.insert_temp(drag, start);
                } else {
                    d.remove::<Grab>(drag);
                }
            });
            ui.horizontal_wrapped(|ui| {
                for (s, name) in [(Side::Outgoing, "Start · out"), (Side::Incoming, "End · in")] {
                    if ui.selectable_label(side == s, name).clicked() {
                        side = s;
                        response.request_focus();
                    }
                }
                ui.checkbox(&mut snap, "Snap 5%");
                if ui.button("Reset curve").clicked() {
                    proposed = Some(Ok(Curve::default()));
                }
            });
            let mut point = curve.point(side);
            let mut velocity = curve.velocity(side);
            ui.push_id(side == Side::Incoming, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let mut edit = |label: &str, value: &mut f64| {
                        let name = ui.label(label);
                        ui.add(egui::DragValue::new(value).speed(0.001).max_decimals(6)).labelled_by(name.id).changed()
                    };
                    let t = edit("Time", &mut point.time);
                    let y = edit("Progress", &mut point.progress);
                    if t || y {
                        proposed = Some(curve.with_point(side, point, false));
                    }
                    let influence = edit("Influence", &mut velocity.influence);
                    let speed = edit("Velocity ×", &mut velocity.speed);
                    if influence || speed {
                        proposed = Some(curve.with_velocity(side, velocity));
                    }
                });
            });
            let error = id.with("error");
            ui.data_mut(|d| {
                d.insert_temp(id, (side, snap));
                if enabled && let Some(result) = proposed {
                    match result {
                        Ok(next) => {
                            *curve = next;
                            d.remove::<String>(error);
                        }
                        Err(reason) => {
                            d.insert_temp(error, reason.to_owned());
                        }
                    }
                }
            });
            if let Some(message) = ui.data(|d| d.get_temp::<String>(error)) {
                ui.colored_label(ui.visuals().error_fg_color, message);
            }
            let p = curve.point(side);
            let label = format!("{side:?} handle · time {:.3} · progress {:.3}", p.time, p.progress);
            let hint = "Drag a handle or use arrows. Shift moves by 0.001. Space switches handles. Velocity is relative to the segment average.";
            ui.label(label.as_str());
            ui.weak(hint);
            response.widget_info(|| WidgetInfo::labeled(egui::Role::Canvas, enabled, format!("{label}. {hint}")));
            if ui.is_rect_visible(rect) {
                let painter = ui.painter_at(rect);
                let ink = ui.visuals().text_color();
                let paper = ui.visuals().extreme_bg_color;
                let accent = ui.visuals().selection.stroke.color;
                let grid = Stroke::new(1.0, ui.visuals().weak_text_color().gamma_multiply(0.4));
                painter.rect_filled(rect, 6, paper);
                let pos = |time, progress| at(Point { time, progress });
                let divisions: i32 = if snap { 20 } else { 4 };
                for i in 0..=divisions {
                    let x = f64::from(i) / f64::from(divisions);
                    painter.line_segment([pos(x, -0.5), pos(x, 1.5)], grid);
                }
                for i in -(divisions / 2)..=3 * divisions / 2 {
                    let y = f64::from(i) / f64::from(divisions);
                    painter.line_segment([pos(0.0, y), pos(1.0, y)], grid);
                }
                let line = (0..=128)
                    .filter_map(|i| {
                        let t = f64::from(i) / 128.0;
                        curve.sample(t).ok().map(|y| pos(t, y))
                    })
                    .collect();
                painter.line(line, Stroke::new(2.5, accent));
                for s in [side.other(), side] {
                    let end = if s == Side::Outgoing { 0.0 } else { 1.0 };
                    let handle = at(curve.point(s));
                    painter.line_segment([pos(end, end), handle], Stroke::new(1.5, ink));
                    painter.circle_filled(pos(end, end), 3.0, ink);
                    painter.circle(handle, 6.0, if side == s { ink } else { paper }, Stroke::new(1.5, ink));
                    if side == s {
                        painter.circle_stroke(handle, 10.0, Stroke::new(2.0, accent));
                    }
                }
                if response.has_focus() && enabled {
                    painter.rect_stroke(rect, 6, Stroke::new(1.5, ink), egui::StrokeKind::Inside);
                }
            }
            if *curve != original {
                response.mark_changed();
            }
            response.on_hover_text(hint).changed()
        }
        let ui: &mut egui::Ui = $ui;
        let panel_id = ui.make_persistent_id($id);
        ui.push_id(panel_id, |ui| show(ui, panel_id.with("curve"), $curve)).inner
    }};
}
