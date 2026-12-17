use super::{MAX_BYTES, apply, encode, reset};
use crate::{Control, ControlKind, Status};
use serde_json::{Value, json};

fn package() -> Status {
    Status {
        id: "studio.grade".into(),
        version: [1, 2, 3],
        digest: "a".repeat(64),
        schema: "recipe",
        finishes: vec!["preview"],
        comparison: None,
        enabled: true,
    }
}

fn controls() -> Vec<Control> {
    [
        ("Gain", ControlKind::Continuous, 1.0),
        ("Steps", ControlKind::Integer, 8.0),
        ("Invert", ControlKind::Toggle, 1.0),
        ("Mode", ControlKind::Choice(vec!["Soft".into(), "Hard".into(), "Even".into()]), 2.0),
    ]
    .into_iter()
    .map(|(label, kind, max)| Control { label: label.into(), kind, min: 0.0, max, default: 0.0, style: Default::default() })
    .collect()
}

const MIX: [f32; 10] = [0.12345679, 7., 1., 2., 0.1, 0.2, 0.3, 1., 0., 0.9];

#[test]
fn round_trip_keeps_colors_and_excludes_review_state() {
    let mut status = package();
    let controls = controls();
    let text = encode(&status, &controls, &MIX).unwrap();
    status.enabled = false;
    status.finishes.clear();
    status.schema = "other";
    assert_eq!(text, encode(&status, &controls, &MIX).unwrap());
    let mut draft = [0.; MIX.len()];
    assert!(apply(&status, &controls, &mut draft, &text).unwrap());
    assert_eq!(draft, MIX);
    assert!(!apply(&status, &controls, &mut draft, &text).unwrap());
    assert!(reset(&controls, &mut draft).unwrap());
    assert_eq!(&draft[..4], &[0.; 4]);
    assert_eq!(&draft[4..], &MIX[4..]);
    assert!(!reset(&controls, &mut draft).unwrap());
}

#[test]
fn invalid_payload_never_changes_even_the_first_value() {
    let status = package();
    let controls = controls();
    let text = encode(&status, &controls, &MIX).unwrap();
    let reject = |input: &str| {
        let mut draft = [0.; MIX.len()];
        assert!(apply(&status, &controls, &mut draft, input).is_err(), "{input}");
        assert_eq!(draft, [0.; MIX.len()]);
    };
    for (pointer, bad) in [
        ("/format", json!(2)),
        ("/id", json!("Studio.grade")),
        ("/version/2", json!(4)),
        ("/digest", json!("b".repeat(64))),
        ("/controls", json!([])),
        ("/controls/0/0", json!("gain")),
        ("/controls/3/0", json!("Steps")),
        ("/controls/0/1", json!(-0.1)),
        ("/controls/1/1", json!(7.5)),
        ("/controls/2/1", json!(0.999999999)),
        ("/controls/2/1", json!(2)),
        ("/controls/3/1", json!(1.5)),
        ("/controls/3/1", json!(3)),
        ("/rgb", json!([[0, 0, 0]])),
        ("/rgb/1", json!([0, 0])),
        ("/rgb/1", json!([0, 0, 0, 0])),
        ("/rgb/1/2", json!(1.00000001)),
        ("/rgb/1/2", Value::Null),
    ] {
        let mut preset: Value = serde_json::from_str(&text).unwrap();
        *preset.pointer_mut(pointer).unwrap() = bad;
        reject(&preset.to_string());
    }
    reject(&text.replacen('{', r#"{"enabled":true,"#, 1));
    reject(&text.replacen('{', r#"{"format":1,"#, 1));
    reject(&text.replace("7.0", "1e999"));
    reject(&format!("{text} {{}}"));
    reject(&format!("{text:width$}", width = MAX_BYTES + 1));
    let mut draft = [0.; MIX.len()];
    assert!(apply(&status, &controls, &mut draft, &format!("{text:MAX_BYTES$}")).unwrap());
}

#[test]
fn copy_rejects_bad_values_and_incomplete_bindings() {
    let status = package();
    let controls = controls();
    for (index, value) in [(0, f32::NAN), (1, 2.5), (2, -1.), (3, 3.), (5, f32::INFINITY), (9, -0.01)] {
        let mut draft = MIX;
        draft[index] = value;
        assert!(encode(&status, &controls, &draft).is_err());
    }
    for count in [0, 3, 5, 6, 9] {
        assert!(encode(&status, &controls, &MIX[..count]).is_err());
    }
    assert!(encode(&status, &[], &[0.; 27]).is_err());
}

#[test]
fn color_only_and_scalar_only_drafts_are_portable() {
    let status = package();
    let controls = controls();
    for (bindings, values) in [(&controls[..], &MIX[..4]), (&controls[..0], &MIX[4..])] {
        let text = encode(&status, bindings, values).unwrap();
        let mut draft = vec![0.; values.len()];
        assert!(apply(&status, bindings, &mut draft, &text).unwrap());
        assert_eq!(draft.as_slice(), values);
    }
}
