use super::{fs, run, tempdir};
use craft_plugin_review::suite::Suite;
use serde_json::Value;

const CARD: &[u8] = include_bytes!("../../../../examples/cards/GuestCard.craftplugin");
const OPTICS: &[u8] = include_bytes!("../../../../examples/recipes/Aureole.craftplugin");
const EMITTER: &[u8] = include_bytes!("../../../../examples/tools/Crosswind.craftplugin");
const CHECK: &[&str] = &["compatibility", "check.craftplugin", "--for", "effectcraft"];

#[test]
fn card_reports_host_route_and_disabled_requirement_without_enabling() {
    let root = tempdir().unwrap();
    let dir = root.path();
    fs::write(dir.join(CHECK[1]), CARD).unwrap();
    let args = ["compatibility", CHECK[1], "--for", "photocraft"];
    let json = run(dir, &[&args[..], &["--json"]].concat(), true);
    let report: Value = serde_json::from_str(&json).unwrap();
    assert_eq!(report["schema"], "craft.compatibility.1");
    assert_eq!(report["host"], "PhotoCraft");
    assert_eq!(report["package"]["id"], "studio.example.guest-card");
    let entry = &report["entries"][0];
    assert_eq!(entry["role"], "Card");
    assert_eq!(entry["decision"], "compatible");
    assert_eq!(entry["descriptor"]["status"]["enabled"], false);
    assert!(!entry["descriptor"]["contract"].is_null());
    assert_eq!(entry["descriptor"]["status"]["digest"], report["package"]["digest"]);
    let text = run(dir, &[&args[..], &["--limit", "ui.card=0"]].concat(), true);
    for expected in ["PhotoCraft", "Guest Card", "Refused", "ui.card", entry["menu"].as_str().unwrap()] {
        assert!(text.contains(expected), "{text}");
    }
}

#[test]
fn suite_continues_after_refusal_and_explains_optional_fallback() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let bytes = Suite::build("org.example.mixed", "Mixed", [2, 0, 1], &[CARD.to_vec(), OPTICS.to_vec(), EMITTER.to_vec()]).unwrap();
    fs::write(dir.join(CHECK[1]), &bytes).unwrap();
    let args = [CHECK, &["--limit", "ui.card=0", "--limit", "gpu.preview=0"]].concat();
    let json = run(dir, &[args.as_slice(), &["--json"]].concat(), true);
    let report: Value = serde_json::from_str(&json).unwrap();
    assert_eq!(report["package"]["id"], "org.example.mixed");
    assert_eq!(report["package"]["digest"], Suite::read(&bytes).unwrap().digest);
    assert_eq!(report["limits"]["gpu.preview"], 0);
    let entries = report["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0]["decision"], "refused");
    assert!(!entries[0]["reason"].as_str().unwrap().is_empty());
    assert_eq!(entries[1]["decision"], "fallback");
    assert!(!entries[1]["notices"].as_array().unwrap().is_empty());
    assert_eq!(entries[2]["decision"], "compatible");
    let text = run(dir, &args, true);
    for expected in ["Refused", "Fallback", "Compatible", "image.optics", "tool.emitter"] {
        assert!(text.contains(expected), "{text}");
    }
    assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
    assert_eq!(fs::read(dir.join(CHECK[1])).unwrap(), bytes);
}

#[test]
fn higher_limit_cannot_add_an_emitter_to_filmcraft() {
    let root = tempdir().unwrap();
    fs::write(root.path().join(CHECK[1]), EMITTER).unwrap();
    let json = run(root.path(), &["compatibility", CHECK[1], "--for", "filmcraft", "--limit", "tool.emitter=65535", "--json"], true);
    let report: Value = serde_json::from_str(&json).unwrap();
    assert_eq!(report["entries"][0]["decision"], "refused");
    assert!(report["entries"][0]["menu"].is_null());
}

#[test]
fn malformed_options_and_invalid_packages_fail_before_a_report() {
    let root = tempdir().unwrap();
    let dir = root.path();
    fs::write(dir.join(CHECK[1]), CARD).unwrap();
    run(dir, &CHECK[..2], false);
    run(dir, &[&CHECK[..3], &["studio"]].concat(), false);
    for bad in ["ui.card", "=1", "ui.card=", "ui.card=-1", "ui.card=65536", "ui.card=1=2", "ui..card=1"] {
        run(dir, &[CHECK, &["--limit", bad]].concat(), false);
    }
    run(dir, &[CHECK, &["--limit", "ui.card=0", "--limit", "ui.card=1"]].concat(), false);
    run(dir, &[CHECK, &["--json", "--json"]].concat(), false);
    fs::write(dir.join(CHECK[1]), b"invalid").unwrap();
    run(dir, CHECK, false);
}

#[test]
fn exported_profiles_round_trip_for_every_editor() {
    use craft_plugin_review::{contract::Profile, library::Host};
    let root = tempdir().unwrap();
    let dir = root.path();
    fs::write(dir.join(CHECK[1]), CARD).unwrap();
    for (editor, host) in [("effectcraft", Host::EffectCraft), ("filmcraft", Host::FilmCraft), ("photocraft", Host::PhotoCraft)] {
        let json = run(dir, &["capabilities", "--for", editor, "--json"], true);
        let saved = Profile::read(json.as_bytes()).unwrap();
        assert_eq!(saved.host, host);
        assert_eq!(serde_json::to_value(&saved).unwrap(), serde_json::to_value(Profile::current(host)).unwrap());
        let text = run(dir, &["capabilities", "--for", editor], true);
        for (name, version) in &saved.capabilities {
            assert!(text.contains(&format!("{name}={version}")), "{text}");
        }
        fs::write(dir.join("saved.json"), json).unwrap();
        let args = ["compatibility", CHECK[1], "--for", editor];
        let current: Value = serde_json::from_str(&run(dir, &[&args[..], &["--json"]].concat(), true)).unwrap();
        let checked: Value = serde_json::from_str(&run(dir, &[&args[..], &["--profile", "saved.json", "--json"]].concat(), true)).unwrap();
        assert!(current.get("profile").is_none());
        assert_eq!(checked["profile"], serde_json::to_value(saved).unwrap());
        assert_eq!(checked["entries"], current["entries"]);
    }
}

#[test]
fn limits_can_reduce_but_never_restore_saved_suite_support() {
    use craft_plugin_review::{contract::Profile, library::Host};
    let root = tempdir().unwrap();
    let dir = root.path();
    let bytes = Suite::build("org.example.mixed", "Mixed", [2, 0, 1], &[CARD.to_vec(), OPTICS.to_vec(), EMITTER.to_vec()]).unwrap();
    fs::write(dir.join(CHECK[1]), bytes).unwrap();
    let mut saved = Profile::current(Host::EffectCraft);
    saved.capabilities.remove("ui.card").unwrap();
    fs::write(dir.join("older.json"), serde_json::to_vec(&saved).unwrap()).unwrap();
    let args = [CHECK, &["--profile", "older.json", "--limit", "ui.card=65535", "--limit", "gpu.preview=0", "--json"]].concat();
    let report: Value = serde_json::from_str(&run(dir, &args, true)).unwrap();
    let entries = report["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0]["decision"], "refused");
    assert!(entries[0]["reason"].as_str().unwrap().contains("ui.card"));
    assert_eq!(entries[1]["decision"], "fallback");
    assert_eq!(entries[2]["decision"], "compatible");
}

#[test]
fn invalid_profiles_stop_before_any_report() {
    use craft_plugin_review::contract::MAX_PROFILE_BYTES;
    let root = tempdir().unwrap();
    let dir = root.path();
    fs::write(dir.join(CHECK[1]), CARD).unwrap();
    let file = dir.join("saved.json");
    let args = [CHECK, &["--profile", "saved.json"]].concat();
    run(dir, &[CHECK, &["--profile"]].concat(), false);
    run(dir, &args, false);
    fs::write(&file, run(dir, &["capabilities", "--for", "filmcraft", "--json"], true)).unwrap();
    let error = run(dir, &args, false);
    assert!(error.contains("FilmCraft") && error.contains("EffectCraft"), "{error}");
    fs::write(&file, "{}").unwrap();
    assert!(run(dir, &args, false).contains("craft-ext capabilities"));
    fs::write(&file, vec![b' '; MAX_PROFILE_BYTES + 1]).unwrap();
    assert!(run(dir, &args, false).contains(&MAX_PROFILE_BYTES.to_string()));
    fs::write(&file, run(dir, &["capabilities", "--for", "effectcraft", "--json"], true)).unwrap();
    run(dir, &[args.as_slice(), &["--profile", "saved.json"]].concat(), false);
}

#[test]
fn limiting_the_wipe_record_reader_leaves_new_transitions_available() {
    let root = tempdir().unwrap();
    let dir = root.path();
    fs::write(dir.join(CHECK[1]), include_bytes!("../../../../examples/tools/WindowSweep.craftplugin")).unwrap();
    let args = ["compatibility", CHECK[1], "--for", "filmcraft", "--limit", "state.wipe=1"];
    let json = run(dir, &[&args[..], &["--json"]].concat(), true);
    let report: Value = serde_json::from_str(&json).unwrap();
    let entry = &report["entries"][0];
    assert_eq!(entry["decision"], "compatible");
    assert_eq!(entry["editing"]["key"], "state.wipe");
    assert_eq!(entry["editing"]["schema"], 2);
    assert_eq!(entry["editing"]["reader"], 1);
    assert_eq!(entry["editing"]["decision"], "incompatible");
    let human = run(dir, &args, true);
    assert!(human.contains("Saved editing · state.wipe v2") && human.contains("reader v1"));
}
