use super::{fs, run, tempdir};
use craft_plugin_review::{glow::MAX_PACKAGE_BYTES, suite::Suite, tool::Tool};
use serde_json::Value;

const CARD: &[u8] = include_bytes!("../../../../examples/cards/GuestCard.craftplugin");
const AUDIO: &[u8] = include_bytes!("../../../../examples/tools/VoiceLift.craftplugin");
const LIGHT: &[u8] = include_bytes!("../../../../examples/tools/StudioRim.craftplugin");
const ARGS: &[&str] = &["compare", "before.craftplugin", "after.craftplugin"];

#[test]
fn suite_matches_ids_across_positions_and_preserves_both_files() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let mut tool = Tool::read(include_bytes!("../../../../examples/tools/MintIslands.json")).unwrap();
    tool.id = "studio.example.voice-lift".into();
    tool.version = [2, 0, 0];
    let before = Suite::build("org.example.show", "Show", [1, 0, 0], &[AUDIO.to_vec(), CARD.to_vec(), LIGHT.to_vec()]).unwrap();
    let after = Suite::build(
        "org.example.show",
        "Show",
        [2, 0, 0],
        &[CARD.to_vec(), tool.pack().unwrap(), include_bytes!("../../../../examples/tools/Crosswind.craftplugin").to_vec()],
    )
    .unwrap();
    fs::write(dir.join(ARGS[1]), &before).unwrap();
    fs::write(dir.join(ARGS[2]), &after).unwrap();
    let output = run(dir, &[ARGS, &["--json"]].concat(), true);
    let report: Value = serde_json::from_str(&output).unwrap();
    assert_eq!(report["prior"]["digest"], Suite::read(&before).unwrap().digest);
    assert_eq!(report["candidate"]["digest"], Suite::read(&after).unwrap().digest);
    let entries = report["entries"].as_array().unwrap();
    assert_eq!(entries.iter().map(|e| e["change"].as_str().unwrap()).collect::<Vec<_>>(), ["changed", "unchanged", "removed", "added"]);
    assert_eq!(entries[0]["prior"]["status"]["id"], entries[0]["candidate"]["status"]["id"]);
    assert_eq!(entries[0]["candidate"]["status"]["enabled"], false);
    assert_eq!(entries[0]["regressions"][0]["host"], "FilmCraft");
    assert!(entries[0]["new_required"].get("package.suite").is_none());
    assert!(entries[1]["regressions"].as_array().unwrap().is_empty());
    assert!(entries[2]["candidate"].is_null());
    assert!(entries[3]["prior"].is_null());
    let text = run(dir, ARGS, true);
    for phrase in ["Advisory", "Requested access", "tool.pattern", "Saved data schema", "Reduced support", "FilmCraft", "Removed", "Added"] {
        assert!(text.contains(phrase), "{text}");
    }
    assert_eq!(fs::read_dir(dir).unwrap().count(), 2);
    assert_eq!(fs::read(dir.join(ARGS[1])).unwrap(), before);
    assert_eq!(fs::read(dir.join(ARGS[2])).unwrap(), after);
}

#[test]
fn single_pair_warns_on_identity_change_and_refuses_invalid_inputs() {
    let root = tempdir().unwrap();
    let dir = root.path();
    fs::write(dir.join(ARGS[1]), CARD).unwrap();
    fs::write(dir.join(ARGS[2]), AUDIO).unwrap();
    let text = run(dir, ARGS, true);
    assert!(text.contains("Different package IDs") && text.contains("Reader schema"));
    run(dir, &[ARGS, &["--install"]].concat(), false);
    fs::write(dir.join(ARGS[2]), vec![0; MAX_PACKAGE_BYTES + 1]).unwrap();
    assert!(run(dir, ARGS, false).contains("Candidate"));
    fs::write(dir.join(ARGS[1]), b"invalid").unwrap();
    fs::write(dir.join(ARGS[2]), CARD).unwrap();
    assert!(run(dir, ARGS, false).contains("Prior"));
}
