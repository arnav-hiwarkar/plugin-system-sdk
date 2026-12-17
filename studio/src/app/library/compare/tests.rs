use super::*;
use craft_plugin_review::{Review, library::Catalog, suite::Suite};
use std::path::Path;

fn example(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples").join(relative)
}

fn first_light() -> Entry {
    Catalog::scan(&example("suites"), || false)
        .unwrap()
        .entries
        .into_iter()
        .find(|entry| entry.descriptor.status.id == "studio.example.aureole")
        .unwrap()
}

#[test]
fn same_member_does_not_authorize_a_different_container() {
    let mut entry = first_light();
    let member = entry.read().unwrap();
    let card = craft_ext::bounded(&example("cards/GuestCard.craftplugin"), MAX_PACKAGE_BYTES).unwrap();
    let origin = entry.suite.as_ref().unwrap();
    let other = Suite::build(&origin.id, "Changed collection", origin.version, &[member.clone(), card]).unwrap();
    assert_eq!(Suite::read(&other).unwrap().member(&entry.descriptor.status.id).unwrap(), member.as_slice());
    assert!(checked_report(&entry, &other, &member).is_err());
    assert!(checked_report(&entry, &member, &member).is_err());
    entry.suite.as_mut().unwrap().digest.clear();
    assert!(choose(&entry, || panic!("stale prior reached picker")).is_err());
}

#[test]
fn selecting_a_member_compares_all_entries_and_lost_requirements() {
    let entry = first_light();
    let summary = choose(&entry, || Some(example("recipes/Aureole.craftplugin"))).unwrap().unwrap();
    let lines = summary.lines.join("\n");
    assert!(lines.contains(&entry.suite.as_ref().unwrap().digest));
    assert!(lines.contains("Removed entry"));
    assert!(lines.contains(&format!("{} · Removed requirement · package.suite", entry.descriptor.status.id)));
    assert!(lines.contains("Reduced support"));
    assert!(!entry.descriptor.status.enabled);
}

#[test]
fn changed_access_and_host_support_are_visible_even_at_the_same_version() {
    let path = example("tools/VoiceLift.craftplugin");
    let mut review = Review::default();
    review.import_file(&path).unwrap();
    let entry = Entry { path, descriptor: review.descriptor().unwrap(), suite: None, conflict: false };
    let summary = choose(&entry, || Some(example("tools/MintIslands.craftplugin"))).unwrap().unwrap();
    assert!(summary.headline.contains("Same version"));
    assert!(summary.headline.contains("SHA-256 changed"));
    let lines = summary.lines.join("\n");
    assert!(lines.contains(&entry.descriptor.permission));
    assert!(lines.contains("New requirement · tool.pattern"));
    assert!(lines.contains("Removed requirement · tool.audio"));
    assert!(lines.contains("Reduced support · FilmCraft"));
    assert!(lines.contains("Different package IDs"));
}

#[test]
fn cancellation_and_invalid_candidates_leave_no_report_or_picker_path() {
    let entry = first_light();
    assert!(choose(&entry, || None).unwrap().is_none());
    let path = example("suites");
    let reason = choose(&entry, || Some(path.clone())).err().unwrap();
    assert!(!reason.contains(&path.display().to_string()));
    assert!(choose(&entry, || Some(example("suites/README.md"))).is_err());
}
