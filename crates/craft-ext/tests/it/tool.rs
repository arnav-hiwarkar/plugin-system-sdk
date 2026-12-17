use super::run;
use craft_ext::tool::{save, verify};
use craft_plugin_review::{
    card::Card,
    tool::{Command, Tool},
};
use std::fs;
use tempfile::tempdir;

#[test]
fn starters_build_typed_packages_and_both_inspectors_report_the_same_import() {
    for kind in ["Audio", "Matte", "Rig", "Bodies", "Wipe", "Markers"] {
        let root = tempdir().unwrap();
        let dir = root.path();
        let json = "org.example.demo.json";
        let package = "org.example.demo.craftplugin";
        run(dir, &["tool", "new", &kind.to_ascii_lowercase(), "--id", "org.example.demo"], true);
        let source = fs::read(dir.join(json)).unwrap();
        let tool = Tool::read(&source).unwrap();
        let editable: serde_json::Value = serde_json::from_slice(&source).unwrap();
        assert!(editable["command"][kind].is_object());
        run(dir, &["tool", "pack", json], true);
        assert_eq!(fs::read(dir.join(package)).unwrap(), tool.pack().unwrap());
        let d = verify(&dir.join(json), &dir.join(package)).unwrap();
        assert!(!d.status.enabled);
        for report in
            [run(dir, &["tool", "inspect", package], true), run(dir, &["inspect", package], true), run(dir, &["tool", "verify", json, package], true)]
        {
            for field in [tool.id.as_str(), tool.schema.as_str(), &d.status.digest, &d.permission, &d.operation, "Off"] {
                assert!(report.contains(field), "{report} missing {field}");
            }
        }
    }
}

#[test]
fn changing_a_default_requires_a_new_package_even_with_the_same_id_and_version() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let json = "org.example.fade.json";
    let package = "org.example.fade.craftplugin";
    let new = ["tool", "new", "wipe", "--id", "org.example.fade"];
    run(dir, &new, true);
    run(dir, &["tool", "pack", json], true);
    let frozen = fs::read(dir.join(package)).unwrap();
    let mut tool = Tool::read(&fs::read(dir.join(json)).unwrap()).unwrap();
    let Command::Wipe(wipe) = &mut tool.command else { panic!("Expected a wipe") };
    wipe.reverse = !wipe.reverse;
    fs::write(dir.join(json), serde_json::to_vec(&tool).unwrap()).unwrap();
    run(dir, &new, false);
    run(dir, &["tool", "verify", json, package], false);
    run(dir, &["tool", "pack", json], false);
    assert_eq!(fs::read(dir.join(package)).unwrap(), frozen);
    run(dir, &["tool", "pack", json, "--output", "revision.craftplugin"], true);
    run(dir, &["tool", "verify", json, "revision.craftplugin"], true);
    assert_eq!(fs::read(dir.join("revision.craftplugin")).unwrap(), tool.pack().unwrap());
    fs::write(dir.join(package), &frozen[..frozen.len() - 1]).unwrap();
    run(dir, &["tool", "inspect", package], false);
}

#[test]
fn reject_foreign_schemas_and_invalid_starters_before_publication() {
    let root = tempdir().unwrap();
    let dir = root.path();
    run(dir, &["tool", "new", "audio", "--id", "bad/id"], false);
    run(dir, &["tool", "new", "script", "--id", "org.example.demo"], false);
    assert_eq!(fs::read_dir(dir).unwrap().count(), 0);
    let card = Card::guest();
    fs::write(dir.join("other.json"), serde_json::to_vec(&card).unwrap()).unwrap();
    fs::write(dir.join("other.craftplugin"), card.pack().unwrap()).unwrap();
    run(dir, &["tool", "inspect", "other.craftplugin"], false);
    run(dir, &["tool", "pack", "other.json", "--output", "failed.craftplugin"], false);
    assert!(!dir.join("failed.craftplugin").exists());
}

#[test]
fn save_preflights_both_paths_and_resumes_an_incomplete_export() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let tool = Tool::read(include_bytes!("../../../../examples/tools/VoiceLift.json")).unwrap();
    let json = dir.join(format!("{}.json", tool.id));
    let binary = dir.join(format!("{}.craftplugin", tool.id));
    fs::write(&binary, b"occupied").unwrap();
    assert!(save(dir, &tool).is_err());
    assert!(!json.exists());
    assert_eq!(fs::read(&binary).unwrap(), b"occupied");
    fs::remove_file(&binary).unwrap();
    let saved = save(dir, &tool).unwrap();
    fs::remove_file(&binary).unwrap();
    assert_eq!(save(dir, &tool).unwrap(), saved);
    assert_eq!(verify(&json, &binary).unwrap().status.id, tool.id);
    fs::remove_file(&binary).unwrap();
    fs::write(&json, b"draft").unwrap();
    assert!(save(dir, &tool).is_err());
    assert!(!binary.exists());
    assert_eq!(fs::read(&json).unwrap(), b"draft");
}
