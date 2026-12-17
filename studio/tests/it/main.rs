//! Exercise the shared macros using Studio's existing egui dependency.
use craft_plugin_review::{Condition, Control, ControlKind, ControlStyle, ControlView, panel::Navigation};
use eframe::egui::{self, Context, Event, Key, Modifiers, RawInput};

fn axis(label: &str) -> Control {
    Control {
        label: label.into(),
        kind: ControlKind::Continuous,
        min: 0.,
        max: 1.,
        default: 0.25,
        style: ControlStyle { compact: true, ..Default::default() },
    }
}

#[test]
fn search_explains_the_reachable_driver_and_preserves_section_context() {
    let mut controls = [axis("Enabled"), axis("Mode"), axis("Gain"), axis("Bias")];
    controls[0].kind = ControlKind::Toggle;
    controls[1].kind = ControlKind::Choice(vec!["Normal".into(), "Manual".into()]);
    controls[1].style.when = Some(Condition { control: "Enabled".into(), equals: 1 });
    controls[2].style.when = Some(Condition { control: "Mode".into(), equals: 1 });
    controls[2].style.section = "Details".into();
    let nav = Navigation { query: "details".into(), ..Default::default() };
    let mut values = [0., 0., 0.72, 0.4];
    assert_eq!(nav.rows(&controls, &values), [3]);
    assert!(nav.hidden_matches(&controls, &values)[0].contains("Enabled"));
    values[0] = 1.;
    assert!(nav.hidden_matches(&controls, &values)[0].contains("Manual"));
    values[1] = 1.;
    assert!(nav.hidden_matches(&controls, &values).is_empty());
    assert_eq!(nav.rows(&controls, &values), [2, 3]);
}

fn run_frame(ctx: &Context, input: RawInput, ui: impl FnMut(&mut egui::Ui)) {
    ctx.run_ui(input, ui).textures_delta.clear();
}

fn press(key: Key, modifiers: Modifiers) -> Event {
    Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
}

#[test]
fn focused_curve_keeps_the_second_handle_across_column_reflow() {
    let ctx = Context::default();
    let mut controls = [axis("In X"), axis("In Y"), axis("Out X"), axis("Out Y")];
    controls[0].style.view = ControlView::Curve;
    controls[2].style.nudge = Some(0.1);
    let before = [0.125, 0.3, 0.6, 0.875, 0.99];
    let mut values = before;
    for (width, key, modifiers) in [
        (620., None, Modifiers::NONE),
        (620., Some(Key::Space), Modifiers::NONE),
        (180., None, Modifiers::NONE),
        (180., Some(Key::ArrowRight), Modifiers::SHIFT),
    ] {
        let mut events = vec![Event::ModifiersChanged(modifiers)];
        events.extend(key.map(|k| press(k, modifiers)));
        let mut changed = false;
        run_frame(&ctx, RawInput { events, ..Default::default() }, |ui| {
            ui.set_width(width);
            let root = ui.make_persistent_id("case").with("bindings");
            let graphic = root.with((0usize, &controls[0].label)).with("graphic");
            let id = graphic.with(("control_canvas", 0usize, &controls[0].label));
            changed |= craft_plugin_review::control_panel!(ui, "case", &controls, &mut values);
            if width == 620. && key.is_none() {
                ui.memory_mut(|m| m.request_focus(id));
            }
            assert!(ui.memory(|m| m.has_focus(id)));
        });
        assert_eq!(changed, key == Some(Key::ArrowRight));
        if !changed {
            assert_eq!(values, before);
        }
    }
    assert_eq!(values[..2], before[..2]);
    assert!((values[2] - 0.61).abs() < 1e-6);
    assert_eq!(values[3..], before[3..]);
}

#[test]
fn resize_during_a_pad_press_does_not_reinterpret_the_pointer() {
    let ctx = Context::default();
    let controls = [axis("Center X"), axis("Center Y")];
    let mut values = [0.1, 0.2, 0.9];
    let pos = egui::pos2(75., 60.);
    let button = |pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    let mut held = None;
    for (width, events) in [(300., vec![]), (300., vec![Event::PointerMoved(pos), button(true)]), (150., vec![button(false)])] {
        run_frame(&ctx, RawInput { events, ..Default::default() }, |ui| {
            ui.set_width(width);
            craft_plugin_review::control_canvas!(ui, ControlView::Pad, &controls, &mut values, 0, Some(1));
        });
        if let Some(previous) = held {
            assert_eq!(values, previous);
        }
        if values[0] != 0.1 {
            held = Some(values);
        }
    }
    assert!(held.is_some());
    assert_eq!(values[2], 0.9);
}

#[test]
fn individual_reset_only_restores_its_binding() {
    let ctx = Context::default();
    let controls = [axis("Gain"), axis("Bias")];
    let mut values = [0.75, 0.8, 0.95];
    let mut center = None;
    let mut edited = false;
    for down in [None, Some(true), Some(false)] {
        let mut events = Vec::new();
        if let Some(pressed) = down {
            let pos = center.expect("reset control was drawn");
            events.push(Event::PointerMoved(pos));
            events.push(Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
        }
        run_frame(&ctx, RawInput { events, ..Default::default() }, |ui| {
            ui.set_width(250.);
            let binding = ui.make_persistent_id("single").with("bindings").with((0usize, &controls[0].label));
            edited |= craft_plugin_review::control_panel!(ui, "single", &controls, &mut values);
            if down.is_none() {
                let rect = ui.ctx().read_response(binding.with("reset")).unwrap().rect;
                center = Some(egui::pos2(rect.left() + 12., rect.center().y));
            }
        });
    }
    assert!(edited);
    assert_eq!(values, [controls[0].default, 0.8, 0.95]);
}

#[test]
fn rgb_panel_keeps_exact_channels_and_scalar_offsets_across_reflow() {
    use craft_plugin_review::{Capabilities, Draft, Review};
    let draft = Draft::from_live("org.example.twocolors", include_bytes!("../../../examples/live/ToneWindow.live")).unwrap();
    let (_, recipe) = draft.prepare().unwrap();
    let mut review = Review::default();
    review.import(&recipe.pack().unwrap()).unwrap();
    let offer = review.offer_with(recipe.settings.operation(), Capabilities::ALL).unwrap();
    assert_eq!(offer.colors.len(), 2);
    let mut values = offer.defaults();
    let start = offer.controls.len();
    assert_eq!(values.len(), start + 6);
    values[start] = 0.12345679;
    let mut expected = values.clone();
    let ctx = Context::default();
    for width in [420.0, 140.0, 350.0] {
        run_frame(&ctx, RawInput::default(), |ui| {
            ui.set_width(width);
            assert!(!craft_plugin_review::color_panel!(ui, &offer, &mut values));
        });
        assert_eq!(values, expected);
    }
    let mut changed = false;
    run_frame(&ctx, RawInput::default(), |ui| {
        let mut index = 0;
        let pick = |_: &mut egui::Ui, rgb: &mut [f32; 3], _: egui::Id| {
            index += 1;
            if index == 1 {
                rgb[2] = f32::NAN;
            } else {
                rgb[1] = 0.475001;
            }
            true
        };
        changed |= craft_plugin_review::color_panel!(ui, &offer, &mut values, pick);
        assert_eq!(index, 2);
    });
    expected[start + 4] = 0.475001;
    assert!(changed);
    assert_eq!(values, expected);
    values.pop();
    run_frame(&ctx, RawInput::default(), |ui| {
        assert!(!craft_plugin_review::color_panel!(ui, &offer, &mut values, |_, _, _| panic!("incomplete draft")));
    });
    assert_eq!(values, expected[..expected.len() - 1]);
}
