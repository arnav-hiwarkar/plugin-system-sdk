use super::*;
use crate::app::library::Browser;
use craft_plugin_review::library::Catalog;
use std::{fs, path::PathBuf};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("studio-copy-{name}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn original() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/suites/FirstLight.craftplugin")
}

#[test]
fn escape_drops_the_proposal_and_stays_in_the_browser() {
    let folder = Folder::new("cancel");
    let mut browser = Browser { visible: true, ..Default::default() };
    browser.library.start(folder.0.clone()).unwrap();
    browser.copy = Some(Page::inspect(Action::Stage, &original(), &folder.0));
    assert!(matches!(browser.copy, Some(Page::Pending(_))));
    let input = egui::RawInput {
        events: vec![egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }],
        ..Default::default()
    };
    let mut output = egui::Context::default().run_ui(input, |ui| browser.show(ui));
    output.textures_delta.clear();
    assert!(browser.visible());
    assert!(browser.copy.is_none());
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 0);
}

#[test]
fn confirmed_suite_refreshes_as_one_file_and_keeps_every_member_off() {
    let folder = Folder::new("suite");
    let mut library = Library::default();
    library.start(folder.0.clone()).unwrap();
    let bytes = fs::read(original()).unwrap();
    let mut source = original();
    for action in [Action::Stage, Action::Retire, Action::Restore] {
        let page = Page::inspect(action, &source, &folder.0);
        let Page::Pending(proposal) = &page else { panic!("Expected a proposal for {action:?}") };
        let shown = proposal.summary().clone();
        assert!(shown.entries.len() > 1);
        assert!(shown.entries.iter().all(|entry| !entry.enabled && entry.digest != shown.digest));
        assert!(!shown.destination.exists());
        library.cursor = Some(0);
        let Page::Complete(receipt, None) = page.confirm(&mut library) else { panic!("Could not confirm {action:?}") };
        assert_eq!(receipt.digest, shown.digest);
        assert_eq!(receipt.destination, shown.destination);
        assert_eq!(fs::read(&receipt.destination).unwrap(), bytes);
        assert_eq!(fs::read(original()).unwrap(), bytes);
        assert!(library.cursor.is_none());
        assert!(library.busy());
        let catalog = Catalog::scan(&folder.0, || false).unwrap();
        if action == Action::Retire {
            assert!(catalog.entries.is_empty());
        } else {
            assert_eq!(catalog.entries.len(), shown.entries.len());
            assert!(catalog.entries.iter().all(|entry| !entry.descriptor.status.enabled));
        }
        source = receipt.destination;
    }
}

#[test]
fn destination_created_after_review_is_preserved_and_confirmation_is_consumed() {
    let folder = Folder::new("collision");
    let mut library = Library::default();
    library.start(folder.0.clone()).unwrap();
    let page = Page::inspect(Action::Stage, &original(), &folder.0);
    let Page::Pending(proposal) = &page else { panic!("Expected a proposal") };
    let path = proposal.summary().destination.clone();
    fs::write(&path, b"keep me").unwrap();
    let result = page.confirm(&mut library);
    assert!(matches!(result, Page::Failed(_)));
    assert_eq!(fs::read(path).unwrap(), b"keep me");
}
