use super::{Path, fs, run, tempdir};
use serde_json::Value;
use sha2::{Digest, Sha256};

fn example(dir: &Path, source: &str, stem: &str) {
    let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/recipes");
    for ext in ["json", "craftplugin"] {
        fs::copy(samples.join(format!("{source}.{ext}")), dir.join(format!("{stem}.{ext}"))).unwrap();
    }
}

#[test]
fn audit_is_sorted_reproducible_and_reports_real_destinations() {
    let root = tempdir().unwrap();
    let dir = root.path();
    example(dir, "Trio", "Second");
    example(dir, "Aureole", "First");
    let args = ["audit", ".", "--for", "photocraft", "--json"];
    let first = run(dir, &args, true);
    assert_eq!(first, run(dir, &args, true));
    let doc: Value = serde_json::from_str(&first).unwrap();
    assert_eq!(doc["schema"], "craft.audit.1");
    assert_eq!(doc["counts"]["PhotoCraft"], 2);
    assert_eq!(doc["counts"]["EffectCraft"], 1);
    assert_eq!(doc["counts"]["FilmCraft"], 1);
    let p = &doc["packages"][0];
    assert_eq!(p["name"], "First");
    assert_eq!(p["id"], "studio.example.aureole");
    let source = fs::read(dir.join("First.json")).unwrap();
    assert_eq!(p["source_sha256"], Sha256::digest(source).iter().map(|b| format!("{b:02x}")).collect::<String>());
    let bytes = fs::read(dir.join("First.craftplugin")).unwrap();
    assert_eq!(p["sha256"], Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect::<String>());
    assert_eq!(doc["packages"][1]["destinations"][0]["editor"], "PhotoCraft");
    assert!(run(dir, &["audit", "."], true).contains("all Off"));
    assert!(run(dir, &["audit", ".", "--for", "effectcraft", "--json"], false).contains("Second"));
    assert_eq!(fs::read_dir(dir).unwrap().count(), 4);
}

#[test]
fn audit_rejects_missing_duplicate_or_mismatched_pairs_without_partial_output() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let args = ["audit", ".", "--json"];
    run(dir, &args, false);
    example(dir, "Trio", "A");
    example(dir, "Trio", "B");
    assert!(run(dir, &args, false).contains("Duplicate ID"));
    fs::remove_file(dir.join("B.json")).unwrap();
    assert!(run(dir, &args, false).contains("Missing editable source"));
    example(dir, "Aureole", "B");
    fs::copy(dir.join("A.craftplugin"), dir.join("B.craftplugin")).unwrap();
    assert!(run(dir, &args, false).contains("different package"));
    fs::remove_file(dir.join("B.craftplugin")).unwrap();
    assert!(run(dir, &args, false).contains("Missing package"));
}

#[test]
fn audit_bounds_directory_size_before_opening_packages() {
    let root = tempdir().unwrap();
    for i in 0..257 {
        fs::write(root.path().join(format!("a{i}.json")), []).unwrap();
    }
    assert!(run(root.path(), &["audit", "."], false).contains("256"));
}

#[cfg(unix)]
#[test]
fn audit_refuses_linked_packages() {
    let root = tempdir().unwrap();
    let dir = root.path();
    example(dir, "Aureole", "A");
    fs::rename(dir.join("A.craftplugin"), dir.join("other")).unwrap();
    std::os::unix::fs::symlink("other", dir.join("A.craftplugin")).unwrap();
    assert!(run(dir, &["audit", "."], false).contains("regular file"));
}

#[test]
fn audit_rebuilds_the_checked_in_catalogue_and_negotiates_every_package() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/recipes");
    let count = fs::read_dir(&dir).unwrap().flatten().filter(|e| e.path().extension().is_some_and(|ext| ext == "craftplugin")).count();
    let json = run(&dir, &["audit", ".", "--json"], true);
    let doc: Value = serde_json::from_str(&json).unwrap();
    let packages = doc["packages"].as_array().unwrap();
    assert_eq!(packages.len(), count);
    assert!(packages.iter().all(|p| !p["destinations"].as_array().unwrap().is_empty()));
    for editor in ["PhotoCraft", "EffectCraft", "FilmCraft"] {
        assert!(doc["counts"][editor].as_u64().unwrap() > 0);
    }
}
