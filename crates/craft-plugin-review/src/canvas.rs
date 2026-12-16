/// Paint a reviewed control using the host's egui. Returns true only for a changed scalar.
/// Keep the native scalar editors available for precise entry and assistive technology.
#[macro_export]
macro_rules! control_canvas {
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
                    let Some(y) = partner.filter(|&y| y != index) else { return false };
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
            if width < 40.0 || !axes.into_iter().all(valid) {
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
            if !ui.is_rect_visible(rect) {
                return false;
            }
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
                if (pressed || clicked || response.dragged_by(primary) || response.drag_stopped_by(primary))
                    && let Some(p) = response.interact_pointer_pos().filter(|p| p.is_finite())
                {
                    if pressed || clicked {
                        response.request_focus();
                        if curve {
                            second = p.distance_sq(point(next[2], next[3])) < p.distance_sq(point(next[0], next[1]));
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
                    let (dx, dy, switch) = ui.input(|i| {
                        let count = |key| i.num_presses(key) as f32;
                        (count(Key::ArrowRight) - count(Key::ArrowLeft), count(Key::ArrowUp) - count(Key::ArrowDown), i.key_pressed(Key::Space))
                    });
                    if curve && switch {
                        second = !second;
                    }
                    let offset = if second { 2 } else { 0 };
                    let step = |i: usize| controls[axes[i]].style.nudge.unwrap_or(range * 0.01);
                    if plane {
                        next[offset] += dx * step(offset);
                        next[offset + 1] += (if curve { dy } else { -dy }) * step(offset + 1);
                    } else {
                        next[0] += (dx + dy) * step(0);
                    }
                }
                if curve {
                    ui.data_mut(|d| d.insert_temp(handle_id, second));
                }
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
