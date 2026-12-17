/// Paint a reviewed control using the host's egui. Returns true only for a changed scalar.
/// Keep the native scalar editors available for precise entry and assistive technology.
#[macro_export]
macro_rules! control_canvas {
    (@path $ui:expr, $controls:expr, $values:expr, $points:expr, $rows:expr) => {{
        fn draw_path(ui: &mut egui::Ui, controls: &[$crate::Control], values: &mut [f32], points: &[$crate::ControlPoint], rows: &[usize]) -> bool {
            use egui::{Key, PointerButton, Sense, Stroke, WidgetInfo, vec2};
            let Some(style) = rows.first().and_then(|&i| controls.get(i)).map(|c| &c.style) else {
                return false;
            };
            let closed = match style.group.split(' ').next() {
                Some("Path") => false,
                Some("Shape") => true,
                _ => return false,
            };
            let in_group = |i: usize| controls.get(i).is_some_and(|c| c.style.group == style.group && c.style.tab == style.tab);
            let path: Vec<_> = points.iter().filter(|p| in_group(p.x) && in_group(p.y)).collect();
            let valid = |i: usize| {
                rows.contains(&i)
                    && $crate::Control::visible(controls, i, values)
                    && values.get(i).is_some_and(|v| (0.0..=1.0).contains(v))
                    && (0.0..=1.0).contains(&controls[i].default)
            };
            let minimum = if closed { 3 } else { 2 };
            let width = ui.available_width().min(360.0);
            if width < 88.0 {
                ui.weak("Widen the panel for the path editor or enter coordinates below.");
                return false;
            }
            if path.len() < minimum || !path.iter().all(|p| valid(p.x) && valid(p.y)) {
                ui.weak(format!("This editor needs at least {minimum} complete X/Y pairs with every coordinate visible and between 0 and 1."));

                return false;
            }
            let keys: Vec<_> = path.iter().map(|p| (p.x, p.y, &p.label)).collect();
            let id = ui.make_persistent_id(("point editor", &style.tab, &style.group, keys));
            let mut active = ui.data(|d| d.get_temp::<usize>(id)).filter(|&i| i < path.len()).unwrap_or(0);
            let (_, rect) = ui.allocate_space(vec2(width, width.min(192.0)));
            let mut response = ui.interact(rect, id, Sense::click_and_drag());
            let enabled = response.enabled() && ui.is_visible();
            let plot = rect.shrink(13.0);
            let point = |x: f32, y: f32| plot.min + vec2(x * plot.width(), y * plot.height());
            let position = |i: usize, v: &[f32]| point(v[path[i].x], v[path[i].y]);
            let primary = PointerButton::Primary;
            let drag_id = id.with("grab");
            type Grab = (egui::Rect, egui::Pos2, [f32; 2]);
            let mut grab = ui.data(|d| d.get_temp::<Grab>(drag_id)).filter(|g| g.0 == plot);
            let mut target = None;
            if enabled {
                let pressed = response.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed());
                if pressed || response.clicked_by(primary) {
                    response.request_focus();
                    grab = None;
                    if let Some(cursor) = response.interact_pointer_pos().filter(|p| p.is_finite()) {
                        let distance = |i| cursor.distance_sq(position(i, values));
                        let mut best = distance(active);
                        for i in 0..path.len() {
                            let d = distance(i);
                            if d < best {
                                active = i;
                                best = d;
                            }
                        }
                        if pressed && best <= 12.0 * 12.0 {
                            let p = path[active];
                            grab = Some((plot, cursor, [values[p.x], values[p.y]]));
                        }
                    }
                }
                if let Some((_, origin, [x, y])) = grab
                    && (response.dragged_by(primary) || response.drag_stopped_by(primary))
                    && let Some(cursor) = response.interact_pointer_pos().filter(|p| p.is_finite())
                {
                    let delta = cursor - origin;
                    target = Some([x + delta.x / plot.width(), y + delta.y / plot.height()]);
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
                                active = (active + 1) % path.len();
                            }
                            let mut count = |key| i.count_and_consume_key(mods, key) as f32;
                            let dx = count(Key::ArrowRight) - count(Key::ArrowLeft);
                            let dy = count(Key::ArrowDown) - count(Key::ArrowUp);
                            if dx != 0.0 || dy != 0.0 {
                                let p = path[active];
                                let step = |axis: usize| controls[axis].style.nudge.unwrap_or(0.01) * if mods.shift { 0.1 } else { 1.0 };
                                target = Some([values[p.x] + dx * step(p.x), values[p.y] + dy * step(p.y)]);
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
                    d.insert_temp(drag_id, start);
                } else {
                    d.remove::<Grab>(drag_id);
                }
            });
            ui.horizontal_wrapped(|ui| {
                for (i, p) in path.iter().enumerate() {
                    if ui.selectable_label(active == i, format!("{}  {}", i + 1, p.label)).clicked() && enabled {
                        active = i;
                        target = None;
                        response.request_focus();
                    }
                }
            });
            let p = path[active];
            let defaults = [controls[p.x].default, controls[p.y].default];
            let current = [values[p.x], values[p.y]];
            if ui.add_enabled(current != defaults, egui::Button::new("Reset point")).on_hover_text(format!("Restore {} X and Y", p.label)).clicked()
                && enabled
            {
                target = Some(defaults);
            }
            if let Some(coords) = target.filter(|v| v.iter().all(|f| f.is_finite())) {
                let next = coords.map(|v| v.clamp(0.0, 1.0));
                if current != next {
                    [values[p.x], values[p.y]] = next;
                    response.mark_changed();
                }
            }
            ui.data_mut(|d| d.insert_temp(id, active));
            let hint = "Drag a point. Space cycles points. Arrow keys move. Hold Shift for fine steps.";
            let label = format!("{}  ·  {}   X {}   Y {}", style.group, p.label, values[p.x], values[p.y]);
            ui.label(label.as_str());
            ui.weak(hint);
            response
                .widget_info(|| WidgetInfo::labeled(egui::Role::Canvas, enabled, format!("{label}. Point {} of {}. {hint}", active + 1, path.len())));
            if ui.is_rect_visible(rect) {
                let painter = ui.painter_at(rect);
                let paper = ui.visuals().extreme_bg_color;
                let ink = ui.visuals().text_color();
                let accent = ui.visuals().selection.stroke.color;
                let grid = Stroke::new(1.0, ui.visuals().weak_text_color().gamma_multiply(0.4));
                painter.rect_filled(rect, 6, paper);
                for tick in 0..=4 {
                    let t = tick as f32 / 4.0;
                    painter.line_segment([point(t, 0.0), point(t, 1.0)], grid);
                    painter.line_segment([point(0.0, t), point(1.0, t)], grid);
                }
                let mut line: Vec<_> = (0..path.len()).map(|i| position(i, values)).collect();
                if closed {
                    line.push(position(0, values));
                }
                painter.line(line, Stroke::new(2.0, accent));
                for i in (0..path.len()).filter(|&i| i != active).chain([active]) {
                    let center = position(i, values);
                    if i == active {
                        painter.circle_stroke(center, 11.5, Stroke::new(2.0, accent));
                    }
                    painter.circle(center, 8.5, if i == active { ink } else { paper }, Stroke::new(1.5, ink));
                    painter.text(center, egui::Align2::CENTER_CENTER, i + 1, egui::FontId::proportional(11.0), if i == active { paper } else { ink });
                }
                if enabled && response.has_focus() {
                    painter.rect_stroke(rect, 6, Stroke::new(1.5, ink), egui::StrokeKind::Inside);
                }
            }
            response.on_hover_text(hint).changed()
        }
        draw_path($ui, $controls, $values, $points, $rows)
    }};
    ($ui:expr, $view:expr, $controls:expr, $values:expr, $index:expr, $partner:expr $(,)?) => {{
        fn draw_canvas(
            ui: &mut egui::Ui,
            view: $crate::ControlView,
            controls: &[$crate::Control],
            values: &mut [f32],
            index: usize,
            partner: Option<usize>,
        ) -> bool {
            use egui::{Key, PointerButton, Rect, Sense, Stroke, WidgetInfo, pos2, vec2};
            use $crate::ControlView::{Curve, Dial, Meter, Pad};

            let Some(control) = controls.get(index) else { return false };
            let width = ui.available_width().min(280.0);
            let (size, axes, hint) = match view {
                Dial => (egui::Vec2::splat(width.min(76.0)), [index; 4], "Turn the dial or use the arrow keys"),
                Meter => (vec2(width, 14.0), [index; 4], "Current level"),
                Pad => {
                    let Some(y) = partner.filter(|&y| y != index) else {
                        ui.weak("The pad needs a matching Y control. Enter X below.");
                        return false;
                    };
                    (vec2(width, width.min(144.0)), [index, y, index, y], "Drag to position or use the arrow keys")
                }
                Curve => {
                    if index.checked_add(3).is_none() {
                        return false;
                    }
                    (
                        vec2(width, width.min(160.0)),
                        [index, index + 1, index + 2, index + 3],
                        "Drag a handle or use the arrow keys. Space switches handles",
                    )
                }
                _ => return false,
            };
            let plane = matches!(view, Pad | Curve);
            let valid = |i: usize| {
                let (Some(c), Some(&v)) = (controls.get(i), values.get(i)) else { return false };
                c.kind.is_continuous()
                    && c.min < c.max
                    && (c.max - c.min).is_finite()
                    && (!plane || (c.min == 0.0 && c.max == 1.0))
                    && c.kind.accepts(c.min, c.max, v)
                    && $crate::Control::visible(controls, i, values)
            };
            if width < 40.0 {
                ui.weak("Widen the panel for the graphic or enter a number below.");
                return false;
            }
            if !axes.into_iter().all(valid) {
                ui.weak(if plane {
                    "The canvas needs every linked coordinate visible and in the 0–1 range. Use the available numeric fields."
                } else {
                    "This graphic needs a continuous parameter within its range. Use the field below."
                });
                return false;
            }

            let meter = matches!(view, Meter);
            let (_, allocated) = ui.allocate_space(size);
            // Justified panel columns can grant a whole row. The dial and its hit target
            // must stay square even when the available row is several times wider.
            let rect = if matches!(view, Dial) {
                let side = allocated.width().min(allocated.height()).min(size.x);
                Rect::from_center_size(allocated.center(), egui::Vec2::splat(side))
            } else {
                allocated
            };
            let id = ui.make_persistent_id(("control_canvas", index, &control.label));
            let mut response = ui.interact(rect, id, if meter { Sense::hover() } else { Sense::click_and_drag() });
            let plot = rect.shrink(9.0);
            let curve = matches!(view, Curve);
            let point = |x: f32, y: f32| plot.min + vec2(x * plot.width(), (if curve { 1.0 - y } else { y }) * plot.height());
            let range = control.max - control.min;
            let fraction = |v: f32| ((v - control.min) / range).clamp(0.0, 1.0);
            let sweep = 1.5 * std::f32::consts::PI;
            let mut next = axes.map(|i| values[i]);
            let handle_id = id.with("second");
            let mut second = curve && ui.data(|d| d.get_temp::<bool>(handle_id).unwrap_or(false));
            let enabled = response.enabled() && ui.is_visible();
            if enabled && !meter {
                let primary = PointerButton::Primary;
                let pressed = response.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed());
                let clicked = response.clicked_by(primary);
                // A reflow under a stationary pointer must never write a new coordinate.
                let gesture = id.with("press bounds");
                let same_bounds = ui.data_mut(|data| {
                    if pressed {
                        data.insert_temp(gesture, rect);
                    }
                    let same = data.get_temp::<Rect>(gesture) == Some(rect);
                    if !same || !response.is_pointer_button_down_on() {
                        data.remove::<Rect>(gesture);
                    }
                    same
                });
                if same_bounds
                    && (pressed || clicked || response.dragged_by(primary) || response.drag_stopped_by(primary))
                    && let Some(p) = response.interact_pointer_pos().filter(|p| p.is_finite())
                {
                    if pressed {
                        response.request_focus();
                        if curve {
                            let a = p.distance_sq(point(next[0], next[1]));
                            let b = p.distance_sq(point(next[2], next[3]));
                            if a != b {
                                second = b < a;
                            }
                        }
                    }
                    if plane {
                        let offset = if second { 2 } else { 0 };
                        let pos = p - plot.min;
                        next[offset] = (pos.x / plot.width()).clamp(0.0, 1.0);
                        let y = (pos.y / plot.height()).clamp(0.0, 1.0);
                        next[offset + 1] = if curve { 1.0 - y } else { y };
                    } else {
                        let delta = p - rect.center();
                        if delta.length_sq() > 9.0 {
                            let t = (0.5 + delta.x.atan2(-delta.y) / sweep).clamp(0.0, 1.0);
                            next[0] = if t == 1.0 { control.max } else { control.min + t * range };
                        }
                    }
                }
                if response.has_focus() {
                    ui.memory_mut(|m| {
                        m.set_focus_lock_filter(id, egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() })
                    });
                    let (dx, dy, switch, scale) = ui.ctx().input_mut(|i| {
                        let mods = i.modifiers;
                        if mods.alt || mods.ctrl || mods.command || mods.mac_cmd {
                            return (0., 0., false, 1.);
                        }
                        let switch = curve && i.consume_key(mods, Key::Space);
                        let mut count = |key| i.count_and_consume_key(mods, key) as f32;
                        (
                            count(Key::ArrowRight) - count(Key::ArrowLeft),
                            count(Key::ArrowUp) - count(Key::ArrowDown),
                            switch,
                            if mods.shift { 0.1 } else { 1. },
                        )
                    });
                    if curve && switch {
                        second = !second;
                    }
                    let offset = if second { 2 } else { 0 };
                    let step = |i: usize| controls[axes[i]].style.nudge.unwrap_or(range * 0.01) * scale;
                    if plane {
                        next[offset] += dx * step(offset);
                        next[offset + 1] += (if curve { dy } else { -dy }) * step(offset + 1);
                    } else {
                        next[0] += (dx + dy) * step(0);
                    }
                }
            }
            if plane {
                ui.horizontal_wrapped(|ui| {
                    if curve {
                        for (which, label) in [(false, "Handle 1"), (true, "Handle 2")] {
                            if ui.selectable_label(second == which, label).clicked() && enabled {
                                second = which;
                                response.request_focus();
                            }
                        }
                        ui.data_mut(|d| d.insert_temp(handle_id, second));
                    }
                    let offset = if second { 2 } else { 0 };
                    let x = controls[axes[offset]].default;
                    let y = controls[axes[offset + 1]].default;
                    let reset = (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y) && (next[offset] != x || next[offset + 1] != y);
                    let label = if curve { "Reset handle" } else { "Reset point" };
                    if ui.add_enabled(reset, egui::Button::new(label)).clicked() && enabled {
                        next[offset] = x;
                        next[offset + 1] = y;
                    }
                });
            }
            if enabled && !meter {
                let count = if curve {
                    4
                } else if plane {
                    2
                } else {
                    1
                };
                for (i, value) in axes.into_iter().zip(next).take(count) {
                    let v = value.clamp(controls[i].min, controls[i].max);
                    if v.is_finite() && values[i] != v {
                        values[i] = v;
                        response.mark_changed();
                    }
                }
            }

            if !meter && response.has_focus() {
                ui.weak("Arrow keys adjust the value. Hold Shift for fine steps.");
            }
            let visuals = ui.visuals();
            let ink = ui.style().interact(&response).fg_stroke.color;
            let accent = visuals.selection.stroke.color;
            let paper = visuals.extreme_bg_color;
            let grid = visuals.weak_text_color().gamma_multiply(0.4);
            let painter = ui.painter_at(rect);
            let t = fraction(values[index]);
            if meter {
                let track = rect.shrink2(vec2(0.0, 3.0));
                painter.rect_filled(track, 4, paper);
                if t > 0.0 {
                    painter.rect_filled(Rect::from_min_size(track.min, vec2(t * track.width(), track.height())), 4, accent);
                }
                for tick in 1..10 {
                    let x = track.left() + track.width() * tick as f32 / 10.0;
                    painter.line_segment([pos2(x, track.top()), pos2(x, track.bottom())], Stroke::new(1.0, paper));
                }
                response.widget_info(|| {
                    WidgetInfo::labeled(egui::Role::Meter, enabled, format!("{} {}{}", control.label, values[index], control.style.unit))
                });
            } else if plane {
                let [x, y, u, v] = axes.map(|i| values[i]);
                let a = point(x, y);
                let b = point(u, v);
                painter.rect_filled(rect, 6, paper);
                for i in 0..=4 {
                    let f = i as f32 * 0.25;
                    let line = Stroke::new(if i == 2 { 1.5 } else { 1.0 }, grid);
                    painter.line_segment([point(f, 0.0), point(f, 1.0)], line);
                    painter.line_segment([point(0.0, f), point(1.0, f)], line);
                }
                let handle = |pos, active| {
                    painter.circle(pos, if active { 5.5 } else { 4.5 }, if active { accent } else { paper }, Stroke::new(1.5, ink));
                };
                if curve {
                    let start = point(0.0, 0.0);
                    let end = point(1.0, 1.0);
                    for segment in [[start, a], [end, b]] {
                        painter.line_segment(segment, Stroke::new(1.0, ink));
                    }
                    let path = (0..=64).map(|i| {
                        let f = i as f32 / 64.0;
                        let g = 1.0 - f;
                        let cubic = |p: f32, q: f32| f * (3.0 * g * (g * p + f * q) + f * f);
                        point(cubic(x, u), cubic(y, v))
                    });
                    painter.line(path.collect(), Stroke::new(2.5, accent));
                    handle(if second { a } else { b }, false);
                    handle(if second { b } else { a }, true);
                } else {
                    painter.line_segment([point(x, 0.0), point(x, 1.0)], Stroke::new(1.0, accent));
                    painter.line_segment([point(0.0, y), point(1.0, y)], Stroke::new(1.0, accent));
                    handle(a, true);
                }
                response.widget_info(|| {
                    let label = if curve {
                        format!("{} curve, first {x:.3}, {y:.3}, second {u:.3}, {v:.3}, editing handle {}", control.label, if second { 2 } else { 1 })
                    } else {
                        format!("{} {x:.3}, {} {y:.3}", control.label, controls[axes[1]].label)
                    };
                    WidgetInfo::labeled(egui::Role::Canvas, enabled, format!("{label}. {hint}"))
                });
            } else {
                let center = rect.center();
                let radius = rect.width() * 0.5 - 6.0;
                let radial = |f: f32, r: f32| {
                    let (sin, cos) = ((f - 0.5) * sweep).sin_cos();
                    center + vec2(sin, -cos) * r
                };
                let arc = |end: f32| (0..=48).map(|i| radial(end * i as f32 / 48.0, radius)).collect();
                painter.circle_filled(center, radius - 4.0, paper);
                painter.line(arc(1.0), Stroke::new(4.0, grid));
                if t > 0.0 {
                    painter.line(arc(t), Stroke::new(4.0, accent));
                }
                painter.line_segment([radial(t, radius * 0.3), radial(t, radius - 6.0)], Stroke::new(2.5, ink));
                painter.circle_filled(radial(t, radius), 3.5, accent);
                response.widget_info(|| WidgetInfo::slider(enabled, f64::from(values[index]), &control.label));
            }
            if response.has_focus() && enabled {
                painter.rect_stroke(rect, 6, Stroke::new(1.5, ink), egui::StrokeKind::Inside);
            }
            response.on_hover_text(hint).changed()
        }

        draw_canvas($ui, $view, $controls, $values, $index, $partner)
    }};
}
