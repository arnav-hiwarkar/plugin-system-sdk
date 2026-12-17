use super::{fs, run, tempdir};
use craft_plugin_review::card::Card;
use serde_json::Value;

#[test]
fn mixed_library_reports_every_file_without_sidecars_or_folder_names() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let folder = dir.to_str().unwrap();
    let mut card = Card::guest();
    fs::write(dir.join("one.craftplugin"), card.pack().unwrap()).unwrap();
    card.badge.default = !card.badge.default;
    fs::write(dir.join("two.craftplugin"), card.pack().unwrap()).unwrap();
    card.version[2] += 1;
    fs::write(dir.join("revision.craftplugin"), card.pack().unwrap()).unwrap();
    fs::write(dir.join("bad.craftplugin"), b"invalid").unwrap();
    fs::write(dir.join("one.json"), b"not a recipe").unwrap();
    fs::write(dir.join("grade.craftplugin"), include_bytes!("../../../../examples/recipes/Aureole.craftplugin")).unwrap();
    let output = run(dir, &["library", folder, "--json"], true);
    assert_eq!(output, run(dir, &["library", ".", "--json"], true));
    assert!(!output.contains(folder));
    let doc: Value = serde_json::from_str(&output).unwrap();
    assert_eq!(doc["schema"], "craft.library.1");
    let entries = doc["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 4);
    for item in entries {
        let d = &item["descriptor"];
        if item["file"] == "grade.craftplugin" {
            assert_eq!(item["example"]["name"], "Aureole");
        } else {
            assert!(item["example"].is_null());
        }
        assert_eq!(d["status"]["enabled"], false);
        assert_eq!(item["conflict"], matches!(item["file"].as_str(), Some("one.craftplugin" | "two.craftplugin")));
        assert!(!d["targets"].as_array().unwrap().is_empty());
        assert!(!d["permission"].as_str().unwrap().is_empty());
    }
    assert_eq!(entries.iter().filter(|e| e["conflict"] == true).count(), 2);
    assert_eq!(doc["rejected"].as_array().unwrap().len(), 1);
    assert_eq!(doc["rejected"][0]["file"], "bad.craftplugin");
    assert!(!doc["rejected"][0]["reason"].as_str().unwrap().is_empty());
    let text = run(dir, &["library", "."], true);
    assert!(text.contains("ID conflict") && text.contains("bad.craftplugin"));
    assert!(run(dir, &["inspect", "one.craftplugin"], true).contains(&card.title));
    assert_eq!(fs::read_dir(dir).unwrap().count(), 6);
}

#[test]
fn library_requires_one_explicit_folder() {
    let root = tempdir().unwrap();
    for args in [&["library"][..], &["library", "--json"], &["library", ".", "--for", "filmcraft"], &["library", "missing", "--json"]] {
        run(root.path(), args, false);
    }
}
