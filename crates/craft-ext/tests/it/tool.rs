use super::run;
use craft_ext::tool::{PRESETS, save, verify};
use craft_plugin_review::{
    card::Card,
    library::Host::{EffectCraft, FilmCraft, PhotoCraft},
    tool::{Command, Tool},
};
use std::fs;
use tempfile::tempdir;

#[test]
fn starters_build_typed_packages_and_both_inspectors_report_the_same_import() {
    let mut seen = std::collections::BTreeSet::new();
    for preset in PRESETS {
        assert!(seen.insert(preset.key), "duplicate starter {}", preset.key);
        let root = tempdir().unwrap();
        let dir = root.path();
        let json = "org.example.demo.json";
        let package = "org.example.demo.craftplugin";
        run(dir, &["tool", "new", preset.key, "--id", "org.example.demo"], true);
        let source = fs::read(dir.join(json)).unwrap();
        let tool = Tool::read(&source).unwrap();
        assert_eq!(tool, Tool { id: "org.example.demo".into(), ..preset.load().unwrap() });
        let editable: serde_json::Value = serde_json::from_slice(&source).unwrap();
        let command_json = serde_json::to_vec(&tool.command).unwrap();
        assert_eq!(editable["command"], serde_json::from_slice::<serde_json::Value>(&command_json).unwrap());
        run(dir, &["tool", "pack", json], true);
        assert_eq!(fs::read(dir.join(package)).unwrap(), tool.pack().unwrap());
        let d = verify(&dir.join(json), &dir.join(package)).unwrap();
        assert!(!d.status.enabled);
        for report in
            [run(dir, &["tool", "inspect", package], true), run(dir, &["inspect", package], true), run(dir, &["tool", "verify", json, package], true)]
        {
            for target in &d.targets {
                assert!(report.contains(&format!("{:?}", target.host)));
                if let Some(reason) = &target.refusal {
                    assert!(report.contains(reason.as_str()), "{report}");
                } else {
                    assert!(!target.menu.is_empty() && !target.selection.is_empty());
                    assert!(report.contains(&target.menu) && report.contains(&target.selection), "{report}");
                }
            }
            for field in [tool.id.as_str(), tool.schema.as_str(), &d.status.digest, &d.permission, &d.operation, "Off"] {
                assert!(report.contains(field), "{report} missing {field}");
            }
        }
    }
}

#[test]
fn mixed_and_unavailable_targets_stay_explicit_and_off() {
    for (key, expected) in [
        ("place", vec![(PhotoCraft, true)]),
        ("fusion", vec![(PhotoCraft, true)]),
        ("notes", vec![(FilmCraft, true)]),
        ("clonekeys", vec![(EffectCraft, true)]),
        ("duplicate", vec![(EffectCraft, true)]),
        ("develop", vec![(PhotoCraft, true)]),
        ("spectrum", vec![(FilmCraft, true)]),
        ("tile-motion", vec![(EffectCraft, true), (FilmCraft, true)]),
        ("flow", vec![(EffectCraft, true), (FilmCraft, true)]),
        ("beats", vec![(EffectCraft, true), (FilmCraft, true)]),
        ("curves", vec![(FilmCraft, true), (PhotoCraft, true)]),
        ("curvestack", vec![(PhotoCraft, true)]),
        ("mix", vec![(EffectCraft, true), (PhotoCraft, true)]),
        ("filter", vec![(EffectCraft, true), (PhotoCraft, true)]),
        ("markers", vec![(EffectCraft, true), (FilmCraft, true)]),
        ("picture", vec![(EffectCraft, true), (FilmCraft, true)]),
        ("stroke", vec![(PhotoCraft, true)]),
        ("retouch", vec![(PhotoCraft, true)]),
        ("pattern", vec![(PhotoCraft, true)]),
        ("restore", vec![(FilmCraft, true)]),
        ("surface", vec![(EffectCraft, true)]),
        ("guides", vec![(EffectCraft, true), (PhotoCraft, true)]),
        ("delivery", vec![(EffectCraft, true), (FilmCraft, true)]),
        ("shake", vec![(EffectCraft, true)]),
        ("wipe", vec![(EffectCraft, true), (FilmCraft, true)]),
    ] {
        let root = tempdir().unwrap();
        let tool = craft_ext::tool::starter(key, "org.example.demo").unwrap();
        let receipt = save(root.path(), &tool).unwrap();
        let descriptor = verify(&root.path().join("org.example.demo.json"), &root.path().join("org.example.demo.craftplugin")).unwrap();
        assert!(!descriptor.status.enabled);
        assert_eq!(descriptor.targets.len(), expected.len());
        for (host, available) in expected {
            let target = descriptor.targets.iter().find(|t| t.host == host).unwrap();
            assert_eq!(target.refusal.is_none(), available);
            let line = receipt.lines().find(|line| line.starts_with(&format!("{host:?} · "))).unwrap();
            if let Some(reason) = &target.refusal {
                assert!(line.contains("Unavailable") && line.contains(reason));
            } else {
                assert!(line.contains(&target.menu) && line.contains(&target.selection));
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
