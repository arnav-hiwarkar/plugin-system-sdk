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

mod local_files {
    use super::*;
    use crate::preferences::files::Files;
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicUsize, Ordering},
    };

    struct Folder(PathBuf);
    impl Folder {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let root = std::env::temp_dir().join(format!("craft-presets-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
        fn file(&self) -> PathBuf {
            self.0.join("draft.json")
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    fn choice_and_read_do_not_change_values_or_publish_without_confirmation() {
        let dir = Folder::new();
        let path = dir.file();
        let mut files = Files::default();
        let status = package();
        let controls = controls();
        let mut draft = MIX;
        let first = files.request(true, &status, &controls, &draft).unwrap();
        let retry = files.retry().unwrap();
        assert!(files.pending() && first.live() && retry.saving());
        files.selected(retry, &path).unwrap();
        assert!(!first.live());
        assert!(files.selected(first, &path).is_err());
        assert!(!path.exists());
        assert!(!files.confirm(&status, &controls, &mut draft).unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), encode(&status, &controls, &draft).unwrap());
        assert!(!files.pending() && files.message().is_some());
        draft.fill(0.0);
        files.display(&status, &draft);
        assert!(files.message().is_none());
        let read = files.request(false, &status, &controls, &draft).unwrap();
        files.selected(read, &path).unwrap();
        assert!(!files.confirm(&status, &controls, &mut draft).unwrap());
        assert_eq!(draft, [0.; 10]);
        let edits = files.display(&status, &draft).2;
        assert!(edits.iter().any(|s| s.starts_with("Gain ")));
        assert!(edits.iter().any(|s| s.starts_with("Color 1 R ")));
        fs::remove_file(path).unwrap();
        assert!(files.confirm(&status, &controls, &mut draft).unwrap());
        assert_eq!(draft, MIX);
        assert!(files.confirm(&status, &controls, &mut draft).is_err());
    }

    #[test]
    fn cancellation_replacement_and_draft_edits_reject_stale_decisions() {
        let dir = Folder::new();
        let path = dir.file();
        let mut files = Files::default();
        let status = package();
        let controls = controls();
        let old = files.request(true, &status, &controls, &MIX).unwrap();
        files.reset();
        let fresh = files.request(true, &status, &controls, &MIX).unwrap();
        assert!(files.selected(old, &path).is_err());
        assert!(fresh.live());
        files.selected(fresh, &path).unwrap();
        let mut draft = MIX;
        draft[0] = 0.5;
        assert!(files.confirm(&status, &controls, &mut draft).is_err());
        assert!(!path.exists());
        let ticket = files.request(true, &status, &controls, &draft).unwrap();
        files.selected(ticket, &path).unwrap();
        fs::write(&path, b"another writer").unwrap();
        assert!(files.confirm(&status, &controls, &mut draft).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"another writer");
        let ticket = files.request(false, &status, &controls, &draft).unwrap();
        files.selected(ticket, &path).unwrap();
        fs::write(&path, encode(&status, &controls, &MIX).unwrap()).unwrap();
        assert!(files.confirm(&status, &controls, &mut draft).is_err());
        assert_eq!(draft[0], 0.5);
        let ticket = files.request(false, &status, &controls, &draft).unwrap();
        files.selected(ticket, &path).unwrap();
        files.confirm(&status, &controls, &mut draft).unwrap();
        let mut changed = controls.clone();
        changed.swap(0, 1);
        assert!(files.confirm(&status, &changed, &mut draft).is_err());
        assert_eq!(draft[0], 0.5);
    }

    #[test]
    fn oversize_and_cross_window_replies_are_refused() {
        let dir = Folder::new();
        let path = dir.file();
        fs::write(&path, vec![b' '; MAX_BYTES + 1]).unwrap();
        let mut left = Files::default();
        let mut right = Files::default();
        let offer = package();
        let controls = controls();
        let picker = left.request(false, &offer, &controls, &MIX).unwrap();
        let other = right.request(false, &offer, &controls, &MIX).unwrap();
        assert!(right.selected(picker.clone(), &path).is_err());
        assert!(other.live() && picker.live());
        assert!(left.selected(picker, &path).is_err());
        drop(right);
        assert!(!other.live());
    }
}
