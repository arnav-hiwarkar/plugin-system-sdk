use super::{PenSample, StrokeStyle};
use crate::{Brush, EXAMPLE_PACK, KNOWN_CAPABILITIES, Mask, Pack, Refusal};

fn brush() -> Brush {
    Pack::load(EXAMPLE_PACK, &KNOWN_CAPABILITIES)
        .unwrap()
        .brush("soft-airbrush")
        .unwrap()
        .clone()
}

fn sample(x: f32, p: f32) -> PenSample {
    PenSample {
        x,
        y: 16.5,
        pressure: Some(p),
        tilt: Some([p, 0.0]),
    }
}

fn style() -> StrokeStyle {
    serde_json::from_str(include_str!("../../examples/stroke-style.json")).unwrap()
}

fn render(style: &StrokeStyle, points: Vec<PenSample>) -> Mask {
    style
        .coverage_until(&brush(), 96, 32, &[points], [0.0; 2], || false)
        .unwrap()
}

#[test]
fn authored_settings_replay_across_linear_subdivision_and_duplicate_samples() {
    let settings = style();
    let (a, b, c) = (sample(8.5, 0.25), sample(40.5, 0.625), sample(72.5, 1.0));
    let expected = render(&settings, vec![a, c]);
    let replay: StrokeStyle =
        serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
    assert_eq!(expected, render(&replay, vec![a, b, b, c]));
    assert_ne!(
        expected,
        render(
            &StrokeStyle {
                seed: settings.seed + 1,
                ..settings.clone()
            },
            vec![a, c]
        )
    );
    assert_ne!(
        expected,
        render(
            &StrokeStyle {
                spacing: Some(2.0),
                ..settings
            },
            vec![a, c]
        )
    );
}

#[test]
fn tilt_moves_coverage_and_pressure_changes_flow() {
    let settings = StrokeStyle {
        tilt_offset: 1.0,
        ..Default::default()
    };
    let dot = sample(16.5, 1.0);
    let right = render(&settings, vec![dot]);
    let left = render(
        &settings,
        vec![PenSample {
            tilt: Some([-1.0, 0.0]),
            ..dot
        }],
    );
    assert!(right.painted_span(16).unwrap().start > left.painted_span(16).unwrap().start);
    let peak = |s: &StrokeStyle| {
        render(s, vec![sample(16.5, 0.5)])
            .data()
            .iter()
            .copied()
            .max()
            .unwrap()
    };
    assert!(
        peak(&StrokeStyle {
            pressure_curve: 1.0,
            ..Default::default()
        }) < peak(&StrokeStyle::default())
    );
    let dry = render(
        &StrokeStyle {
            tilt_flow: 1.0,
            ..settings
        },
        vec![dot],
    );
    assert!(dry.damage_runs().next().is_none());
}

#[test]
fn cancelled_before_allocation_or_mid_stroke_never_returns_a_mask() {
    let settings = style();
    let strokes = [vec![sample(4.0, 0.2), sample(84.0, 1.0)]];
    for stop in [1, 7] {
        let mut calls = 0;
        let result = settings.coverage_until(&brush(), 96, 32, &strokes, [0.0; 2], || {
            calls += 1;
            calls == stop
        });
        assert_eq!(result, Err(Refusal::Stroke("cancelled")));
    }
    let expected = render(&settings, strokes[0].clone());
    assert_eq!(
        expected,
        settings
            .coverage_until(&brush(), 96, 32, &strokes, [0.0; 2], || false)
            .unwrap()
    );
}

#[test]
fn sparse_runs_reconstruct_clipped_islands_without_the_gap() {
    let settings = StrokeStyle::default();
    let strokes = [vec![sample(100.0, 1.0)], vec![sample(195.0, 1.0)]];
    let mask = settings
        .coverage_until(&brush(), 96, 32, &strokes, [100.0, 0.0], || false)
        .unwrap();
    let mut rebuilt = vec![0; mask.data().len()];
    let mut middle = 0;
    for (y, x, bytes) in mask.damage_runs() {
        assert!(bytes.iter().all(|&v| v != 0));
        middle += usize::from(y == 16);
        let offset = y * mask.width() + x;
        rebuilt[offset..offset + bytes.len()].copy_from_slice(bytes);
    }
    assert_eq!(middle, 2);
    assert_eq!(rebuilt, mask.data());
}

#[test]
fn invalid_controls_missing_channels_and_excessive_work_are_refused() {
    assert!(serde_json::from_str::<StrokeStyle>(r#"{"random":true}"#).is_err());
    for settings in [
        StrokeStyle {
            spacing: Some(0.0),
            ..style()
        },
        StrokeStyle {
            scatter: f32::NAN,
            ..style()
        },
        StrokeStyle {
            tilt_flow: 1.1,
            ..style()
        },
    ] {
        assert!(settings.validate().is_err());
    }
    let dot = sample(12.0, 0.4);
    for bad in [
        PenSample { tilt: None, ..dot },
        PenSample {
            pressure: None,
            ..dot
        },
        PenSample {
            tilt: Some([f32::NAN, 0.0]),
            ..dot
        },
    ] {
        assert!(
            style()
                .coverage_until(&brush(), 32, 32, &[vec![bad]], [0.0; 2], || false)
                .is_err()
        );
    }
    let long = [vec![sample(0.0, 1.0), sample(15000.0, 1.0)]];
    assert_eq!(
        style().coverage_until(&brush(), 32, 32, &long, [0.0; 2], || false),
        Err(Refusal::TooManyDabs)
    );
}

#[test]
fn neutral_dot_reuses_the_bound_preset_falloff() {
    let brush = brush();
    let point = sample(24.5, 0.75);
    let original = brush
        .coverage(
            96,
            32,
            &[vec![crate::StrokePoint {
                x: point.x,
                y: point.y,
                pressure: 0.75,
            }]],
            [0.0; 2],
        )
        .unwrap();
    assert_eq!(
        original,
        render(
            &StrokeStyle::default(),
            vec![PenSample {
                tilt: None,
                ..point
            }]
        )
    );
}
