use super::run;
use craft_ext::card::{save, verify};
use craft_plugin_review::card::Card;
use std::fs;
use tempfile::tempdir;

#[test]
fn edited_card_round_trips_and_rejects_a_different_revision_with_the_same_identity() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let json = "org.example.score.json";
    let package = "org.example.score.craftplugin";
    let create = ["card", "new", "--id", "org.example.score"];
    run(dir, &create, true);
    let mut editable: serde_json::Value = serde_json::from_slice(&fs::read(dir.join(json)).unwrap()).unwrap();
    editable["headline"]["label"] = "Score".into();
    editable["badge"]["label"] = "Final".into();
    let edited = serde_json::to_vec(&editable).unwrap();
    fs::write(dir.join(json), &edited).unwrap();
    run(dir, &create, false);
    let original = Card::read(&edited).unwrap();
    run(dir, &["card", "pack", json], true);
    let frozen = fs::read(dir.join(package)).unwrap();
    assert_eq!(frozen, original.pack().unwrap());
    let offer = verify(&dir.join(json), &dir.join(package)).unwrap();
    assert_eq!(offer.card, original);
    assert!(!offer.status.enabled);
    for output in [run(dir, &["card", "inspect", package], true), run(dir, &["card", "verify", json, package], true)] {
        assert!(output.contains(&offer.status.digest));
        assert!(output.contains("Score") && output.contains("Final"));
    }
    editable["badge"]["default"] = (!original.badge.default).into();
    fs::write(dir.join(json), serde_json::to_vec(&editable).unwrap()).unwrap();
    run(dir, &["card", "verify", json, package], false);
    run(dir, &["card", "pack", json], false);
    assert_eq!(fs::read(dir.join(package)).unwrap(), frozen);
    run(dir, &["card", "pack", json, "--output", "second.craftplugin"], true);
    run(dir, &["card", "verify", json, "second.craftplugin"], true);
    fs::write(dir.join(package), &frozen[..frozen.len() - 1]).unwrap();
    run(dir, &["card", "inspect", package], false);
}

#[test]
fn invalid_identity_and_duplicate_slots_leave_no_output() {
    let root = tempdir().unwrap();
    let dir = root.path();
    run(dir, &["card", "new", "--id", "bad/id"], false);
    assert_eq!(fs::read_dir(dir).unwrap().count(), 0);
    run(dir, &["card", "new", "--id", "org.example.invalid"], true);
    let json = "org.example.invalid.json";
    let mut editable: serde_json::Value = serde_json::from_slice(&fs::read(dir.join(json)).unwrap()).unwrap();
    editable["badge"]["id"] = editable["headline"]["id"].clone();
    fs::write(dir.join(json), serde_json::to_vec(&editable).unwrap()).unwrap();
    run(dir, &["card", "pack", json, "--output", "bad.craftplugin"], false);
    assert!(!dir.join("bad.craftplugin").exists());
}

#[test]
fn save_checks_both_paths_before_writing_and_can_resume_a_partial_pair() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let card = Card::guest();
    let json = dir.join(format!("{}.json", card.id));
    let package = dir.join(format!("{}.craftplugin", card.id));
    fs::write(&package, b"occupied").unwrap();
    assert!(save(dir, &card).is_err());
    assert!(!json.exists());
    assert_eq!(fs::read(&package).unwrap(), b"occupied");
    fs::remove_file(&package).unwrap();
    let saved = save(dir, &card).unwrap();
    fs::remove_file(&package).unwrap();
    assert_eq!(save(dir, &card).unwrap(), saved);
    assert_eq!(verify(&json, &package).unwrap().card, card);
    fs::remove_file(&package).unwrap();
    fs::write(&json, b"draft").unwrap();
    assert!(save(dir, &card).is_err());
    assert!(!package.exists());
    assert_eq!(fs::read(&json).unwrap(), b"draft");
}
