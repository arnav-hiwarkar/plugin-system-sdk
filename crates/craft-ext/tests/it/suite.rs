use super::{fs, run, tempdir};
use craft_ext::suite::{member, save};
use craft_plugin_review::{glow::MAX_PACKAGE_BYTES, suite::Suite};
use serde_json::Value;
use std::path::Path;

// Reuse the kit's own showcase packages and their original declarations.
const FIRST: &[u8] = include_bytes!("../../../../examples/recipes/Afterlight.craftplugin");
const SECOND: &[u8] = include_bytes!("../../../../examples/recipes/Airwave.craftplugin");
const PACK: &[&str] = &["suite", "pack", "org.example.light", "Two looks", "looks.craftplugin", "a.craftplugin", "b.craftplugin"];

fn inputs(dir: &Path) {
    fs::write(dir.join("a.craftplugin"), FIRST).unwrap();
    fs::write(dir.join("b.craftplugin"), SECOND).unwrap();
}

#[test]
fn inspection_preserves_member_bytes_and_reports_access_without_enabling() {
    let root = tempdir().unwrap();
    let dir = root.path();
    inputs(dir);
    let message = run(dir, &[PACK, &["--version", "2.4.1"]].concat(), true);
    let file = dir.join("looks.craftplugin");
    let suite = Suite::open(&file).unwrap();
    assert!(message.contains(&suite.digest));
    let text = run(dir, &["suite", "inspect", "looks.craftplugin"], true);
    let json = run(dir, &["suite", "inspect", "looks.craftplugin", "--json"], true);
    let report: Value = serde_json::from_str(&json).unwrap();
    assert_eq!(report["id"], PACK[2]);
    assert_eq!(report["title"], PACK[3]);
    assert_eq!(report["version"], serde_json::json!([2, 4, 1]));
    assert_eq!(report["digest"], suite.digest);
    let entries = report["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    for (id, bytes) in [("studio.example.afterlight", FIRST), ("studio.example.airwave", SECOND)] {
        let item = entries.iter().find(|d| d["status"]["id"] == id).unwrap();
        assert_eq!(item["status"]["enabled"], false);
        assert!(!item["targets"].as_array().unwrap().is_empty());
        let permission = item["permission"].as_str().unwrap();
        assert!(!permission.is_empty() && text.contains(permission) && text.contains(id));
        assert_eq!(suite.member(id).unwrap(), bytes);
    }
    assert!(member(&file).is_err());
    assert_eq!(fs::read_dir(dir).unwrap().count(), 3);
}

#[test]
fn a_suite_never_replaces_an_existing_file_or_becomes_a_member() {
    let root = tempdir().unwrap();
    let dir = root.path();
    inputs(dir);
    let file = dir.join("looks.craftplugin");
    run(dir, PACK, true);
    let original = fs::read(&file).unwrap();
    assert_eq!(Suite::read(&original).unwrap().version, [1, 0, 0]);
    run(dir, PACK, false);
    run(dir, &[PACK, &["--version", "2.0.0"]].concat(), false);
    assert_eq!(fs::read(&file).unwrap(), original);
    run(dir, &["suite", "pack", "org.example.outer", "Nested", "outer.craftplugin", "looks.craftplugin", "b.craftplugin"], false);
    let other = dir.join("outer.craftplugin");
    assert!(save(&other, FIRST).is_err());
    assert!(!other.exists());
    assert_eq!(save(&other, &original).unwrap(), Suite::read(&original).unwrap().digest);
}

#[test]
fn invalid_inputs_leave_no_output() {
    let root = tempdir().unwrap();
    let dir = root.path();
    inputs(dir);
    run(dir, &PACK[..6], false);
    run(dir, &[PACK, &["--version", "1.0"]].concat(), false);
    run(dir, &[PACK, &["--version", "1.0.0", "--version", "2.0.0"]].concat(), false);
    run(dir, &[PACK, &["a.craftplugin"; 15]].concat(), false);
    run(dir, &["suite", "inspect", "a.craftplugin", "--json"], false);
    let second = dir.join("b.craftplugin");
    fs::write(&second, FIRST).unwrap();
    run(dir, PACK, false);
    fs::File::create(&second).unwrap().set_len(MAX_PACKAGE_BYTES as u64 + 1).unwrap();
    assert!(member(&second).is_err());
    run(dir, PACK, false);
    assert!(!dir.join("looks.craftplugin").exists());
}

#[test]
fn library_rechecks_the_whole_suite_even_for_an_unchanged_member() {
    use craft_plugin_review::{Review, library::Catalog};
    let root = tempdir().unwrap();
    let dir = root.path();
    let make = |title| Suite::build("org.example.light", title, [1, 0, 0], &[FIRST.to_vec(), SECOND.to_vec()]).unwrap();
    let path = dir.join("palette.craftplugin");
    fs::write(&path, make("Palette")).unwrap();
    let scan = Catalog::scan(dir, || false).unwrap();
    assert_eq!(scan.entries.len(), 2);
    let mut review = Review::default();
    let second = &scan.entries[1];
    assert_eq!(second.read().unwrap(), SECOND);
    assert!(!second.open(&mut review).unwrap().enabled);
    fs::write(&path, make("Edited")).unwrap();
    assert!(second.open(&mut review).is_err());
    assert!(review.descriptor().is_err());
    fs::write(dir.join("other.craftplugin"), make("Original")).unwrap();
    let scan = Catalog::scan(dir, || false).unwrap();
    assert_eq!(scan.entries.len(), 4);
    assert!(scan.entries.iter().all(|e| e.conflict && e.read().is_err()));
}

#[test]
fn changing_a_sibling_revokes_unrelated_retained_requests_before_consent() {
    use craft_plugin_review::{Review, card::Card, library::Catalog};
    let root = tempdir().unwrap();
    let path = root.path().join("cards.craftplugin");
    let make = |title: &str| {
        let mut other = Card::guest();
        other.id = "org.example.other".into();
        other.title = title.into();
        Suite::build("org.example.cards", "Two cards", [1, 0, 0], &[Card::guest().pack().unwrap(), other.pack().unwrap()]).unwrap()
    };
    fs::write(&path, make("Original")).unwrap();
    let library = Catalog::scan(root.path(), || false).unwrap();
    let mut review = Review::default();
    library.entries[0].open(&mut review).unwrap();
    let offer = review.card_offer().unwrap();
    let grant = review.enable_card(&offer, 1).unwrap();
    fs::write(&path, make("Changed")).unwrap();
    assert!(review.enable_card(&offer, 2).is_err());
    assert!(grant.check(&review, &1).is_err());
    fs::write(&path, make("Original")).unwrap();
    assert!(review.enable_card(&offer, 1).is_err());
}
