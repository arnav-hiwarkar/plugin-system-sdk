//! Explicit local package copies. The host owns directory selection and confirmation.
use crate::{
    Review, Status, package_digest, read_package,
    suite::{self, Suite},
};
use serde::Serialize;
use std::{
    fs::{self, File, Metadata},
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Action {
    Stage,
    Retire,
    Restore,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Summary {
    pub action: Action,
    pub source: PathBuf,
    pub destination: PathBuf,
    pub id: String,
    pub version: [u32; 3],
    pub digest: String,
    pub entries: Vec<Status>,
}

/// Display the summary before confirmation. Dropping the proposal cancels without writes.
#[derive(Debug)]
pub struct Proposal {
    summary: Summary,
    anchor: PathBuf,
    folder: PathBuf,
    source: PathBuf,
    directory_info: Metadata,
}

fn absent(path: &Path) -> Result<(), String> {
    match path.symlink_metadata() {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("Cannot check {}. {e}", path.display())),
        Ok(_) => Err(format!("{} already exists. No replacement is allowed.", path.display())),
    }
}

fn selected(path: &Path, directory: bool) -> Result<(PathBuf, Metadata), String> {
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        if let Some(Component::Prefix(prefix)) = path.components().next()
            && !matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
        {
            return Err("Choose a local disk path.".into());
        }
    }
    let info = path.symlink_metadata().map_err(|e| e.to_string())?;
    if (directory && !info.is_dir()) || (!directory && !info.is_file()) {
        return Err("Choose a regular package and an existing local folder without links.".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if info.file_attributes() & 0x400 != 0 {
            return Err("Choose a local path without reparse points.".into());
        }
    }
    let resolved = path.canonicalize().map_err(|e| e.to_string())?;
    Ok((resolved, info))
}

#[cfg(unix)]
fn same_file(a: &Metadata, b: &Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    (a.dev(), a.ino()) == (b.dev(), b.ino())
}

#[cfg(not(unix))]
fn same_file(a: &Metadata, b: &Metadata) -> bool {
    a.created().is_ok_and(|time| b.created().ok() == Some(time))
}

fn verified(path: &Path, digest: &str) -> Result<Metadata, String> {
    let (_, info) = selected(path, false)?;
    if package_digest(&read_package(path)?) != digest {
        return Err("Package changed. Inspect it again.".into());
    }
    Ok(info)
}

fn check_link(anchor: &Path, path: &Path, digest: &str) -> Result<(), String> {
    if !same_file(&verified(anchor, digest)?, &verified(path, digest)?) {
        return Err("This file does not match the managed copy.".into());
    }
    Ok(())
}

impl Proposal {
    /// The source is the original for Stage and the previous managed destination otherwise.
    pub fn inspect(action: Action, source: &Path, folder: &Path) -> Result<Self, String> {
        let (root, directory_info) = selected(folder, true)?;
        let (input, _) = selected(source, false)?;
        let bytes = read_package(&input)?;
        let digest = package_digest(&bytes);
        let (id, version, entries) = if suite::is_suite(&bytes) {
            let suite = Suite::read(&bytes)?;
            let entries = suite.entries().iter().map(|entry| entry.status.clone()).collect();
            (suite.id, suite.version, entries)
        } else {
            let status = Review::default().import(&bytes)?;
            (status.id.clone(), status.version, vec![status])
        };
        let active = root.join(format!("craft-local-{digest}.craftplugin"));
        let retired = root.join(format!("craft-local-{digest}.retired"));
        let anchor = root.join(format!(".craft-local-{digest}.copy"));
        let destination = match action {
            Action::Stage => {
                absent(&anchor)?;
                absent(&retired)?;
                active
            }
            Action::Retire | Action::Restore => {
                let (expected, target) = if action == Action::Retire { (active, retired) } else { (retired, active) };
                if input != expected {
                    return Err("Select the exact managed file in the chosen folder.".into());
                }
                check_link(&anchor, &expected, &digest)?;
                target
            }
        };
        absent(&destination)?;
        Ok(Self {
            summary: Summary { action, source: input, destination, id, version, digest, entries },
            anchor,
            source: source.to_owned(),
            folder: folder.to_owned(),
            directory_info,
        })
    }

    pub fn summary(&self) -> &Summary {
        &self.summary
    }

    /// Consume the inspected operation, checking the complete file digest again.
    pub fn confirm(self, expected_digest: &str) -> Result<Summary, String> {
        let s = &self.summary;
        if expected_digest != s.digest {
            return Err("Confirm the exact file digest shown in the proposal.".into());
        }
        let fresh = Self::inspect(s.action, &self.source, &self.folder)?;
        if fresh.summary != *s || !same_file(&fresh.directory_info, &self.directory_info) {
            return Err("Selection changed. Inspect the copy again.".into());
        }
        if s.action == Action::Stage {
            self.stage()?;
        } else {
            self.publish()?;
        }
        Ok(self.summary)
    }

    fn stage(&self) -> Result<(), String> {
        let s = &self.summary;
        let bytes = read_package(&s.source)?;
        if package_digest(&bytes) != s.digest {
            return Err("The original package changed.".into());
        }
        let mut file = File::create_new(&self.anchor).map_err(|e| format!("Cannot create local copy. {e}"))?;
        let identity = file.metadata().map_err(|e| format!("Check incomplete copy at {}. {e}", self.anchor.display()))?;
        let result = file.write_all(&bytes).and_then(|()| file.sync_all()).map_err(|e| format!("Cannot write local copy. {e}")).and_then(|()| {
            if !same_file(&identity, &verified(&self.anchor, &s.digest)?) {
                return Err("The local copy changed.".into());
            }
            verified(&s.source, &s.digest)?;
            self.publish()
        });
        if let Err(error) = result {
            return Err(cleanup(&self.anchor, &identity, error));
        }
        Ok(())
    }

    fn publish(&self) -> Result<(), String> {
        let s = &self.summary;
        let (root, directory_info) = selected(&self.folder, true)?;
        if s.destination.parent() != Some(root.as_path()) || !same_file(&self.directory_info, &directory_info) {
            return Err("Selected folder changed.".into());
        }
        let identity = verified(&self.anchor, &s.digest)?;
        fs::hard_link(&self.anchor, &s.destination).map_err(|e| format!("Cannot create {} without replacing files. {e}", s.destination.display()))?;
        let result = check_link(&self.anchor, &s.destination, &s.digest).and_then(|()| {
            if s.action == Action::Stage {
                verified(&s.source, &s.digest)?;
            } else {
                check_link(&self.anchor, &s.source, &s.digest)?;
                fs::remove_file(&s.source).map_err(|e| format!("Cannot move the managed copy. {e}"))?;
            }
            Ok(())
        });
        result.map_err(|error| cleanup(&s.destination, &identity, error))
    }
}

fn cleanup(path: &Path, identity: &Metadata, error: String) -> String {
    if selected(path, false).is_ok_and(|(_, info)| same_file(identity, &info)) && fs::remove_file(path).is_ok() {
        error
    } else {
        format!("{error} Could not safely undo the operation. Check {}.", path.display())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Catalog;
    use std::sync::atomic::{AtomicU64, Ordering};

    const CARD: &[u8] = include_bytes!("../../../examples/cards/GuestCard.craftplugin");
    const LIGHT: &[u8] = include_bytes!("../../../examples/tools/StudioRim.craftplugin");

    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!("craft-copy-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            fs::create_dir(&path).unwrap();
            Self(path.canonicalize().unwrap())
        }

        fn original(&self, bytes: &[u8]) -> PathBuf {
            let source = self.0.join("original.bin");
            fs::write(&source, bytes).unwrap();
            source
        }

        fn inspect(&self, action: Action, source: &Path) -> Proposal {
            Proposal::inspect(action, source, &self.0).unwrap()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    fn confirm(proposal: Proposal) -> Summary {
        let digest = proposal.summary().digest.clone();
        proposal.confirm(&digest).unwrap()
    }

    #[test]
    fn single_and_suite_round_trip_without_enabling_or_touching_originals() {
        let suite = Suite::build("org.example.production", "Production", [1, 2, 3], &[CARD.to_vec(), LIGHT.to_vec()]).unwrap();
        for (bytes, count) in [(CARD, 1), (suite.as_slice(), 2)] {
            let folder = Folder::new();
            let original = folder.original(bytes);
            let staged = confirm(folder.inspect(Action::Stage, &original));
            assert_eq!(staged.entries.len(), count);
            assert!(staged.entries.iter().all(|status| !status.enabled));
            assert_eq!(fs::read(&staged.destination).unwrap(), bytes);
            assert_eq!(Catalog::scan(&folder.0, || false).unwrap().entries.len(), count);
            assert!(Proposal::inspect(Action::Retire, &original, &folder.0).is_err());
            let retired = confirm(folder.inspect(Action::Retire, &staged.destination));
            assert!(Catalog::scan(&folder.0, || false).unwrap().entries.is_empty());
            assert!(Proposal::inspect(Action::Stage, &original, &folder.0).is_err());
            let restored = confirm(folder.inspect(Action::Restore, &retired.destination));
            assert_eq!(restored.destination, staged.destination);
            assert_eq!(restored.entries, staged.entries);
            assert_eq!(fs::read(original).unwrap(), bytes);
        }
    }

    #[cfg(unix)]
    #[test]
    fn output_directory_replacement_requires_another_picker_decision() {
        use crate::output::Destination;
        let folder = Folder::new();
        let parent = folder.0.join("chosen");
        let moved = folder.0.join("moved");
        fs::create_dir(&parent).unwrap();
        let file = parent.join("strokes");
        for suffix in ["strokes/", "strokes/."] {
            assert!(Destination::capture(&parent.join(suffix)).is_err());
        }
        let chosen = Destination::capture(&file).unwrap();
        let staged = chosen.stage(b"strokes", || Ok(())).unwrap();
        let temporary = staged.temporary().to_owned();
        fs::rename(&parent, &moved).unwrap();
        fs::create_dir(&parent).unwrap();
        assert!(chosen.stage(b"changed", || Ok(())).is_err());
        fs::write(&temporary, b"unrelated").unwrap();
        assert!(staged.publish().is_err());
        assert_eq!(fs::read_dir(&moved).unwrap().count(), 0);
        assert_eq!(fs::read(&temporary).unwrap(), b"unrelated");
        assert!(!file.exists());
        Destination::capture(&file).unwrap().stage(b"confirmed", || Ok(())).unwrap().publish().unwrap();
        assert_eq!(fs::read(file).unwrap(), b"confirmed");
    }

    #[test]
    fn retiring_a_source_between_preview_and_adoption_revokes_sibling_grants() {
        let folder = Folder::new();
        let original = folder.original(LIGHT);
        let staged = confirm(folder.inspect(Action::Stage, &original));
        let mut review = Review::default();
        review.import_file(&staged.destination).unwrap();
        let offer = review.tool_offer(crate::library::Host::EffectCraft).unwrap();
        let grant = review.enable_tool(&offer, ()).unwrap();
        let sibling = review.enable_tool(&offer, ()).unwrap();
        let ticket = grant.begin(&review, &()).unwrap();
        let retired = confirm(folder.inspect(Action::Retire, &staged.destination));
        assert!(grant.finish(&review, &(), &ticket).is_err());
        confirm(folder.inspect(Action::Restore, &retired.destination));
        assert!(sibling.cancellation().is_cancelled());
        assert!(!offer.is_current(&review));
        assert!(review.tool_offer(crate::library::Host::EffectCraft).is_err());
        assert!(review.compare("new receipt").is_err());
        assert!(review.enable_tool(&offer, ()).is_err());
        assert!(!review.import_file(&staged.destination).unwrap().enabled);
        assert!(!offer.is_current(&review));
        assert!(review.tool_offer(crate::library::Host::EffectCraft).unwrap().is_current(&review));
    }

    #[test]
    fn replacing_only_the_suite_sibling_invalidates_the_card_preview() {
        let folder = Folder::new();
        let build = |other: &[u8]| Suite::build("org.example.production", "Production", [1, 2, 3], &[CARD.to_vec(), other.to_vec()]).unwrap();
        let path = folder.0.join("test.craftplugin");
        fs::write(&path, build(LIGHT)).unwrap();
        let mut review = Review::default();
        let report = Catalog::scan(&folder.0, || false).unwrap();
        let entry = report.entries.iter().find(|e| e.descriptor.status.schema == crate::card::SCHEMA_ID).unwrap();
        entry.open(&mut review).unwrap();
        let offer = review.card_offer().unwrap();
        let grant = review.enable_card(&offer, ()).unwrap();
        let proposal = grant.propose(&review, &(), &offer.card.defaults()).unwrap();
        fs::write(&path, build(include_bytes!("../../../examples/tools/VoiceLift.craftplugin"))).unwrap();
        assert!(grant.finish_preview(&review, &(), &proposal).is_err());
        assert!(!offer.is_current(&review));
        assert!(review.card_offer().is_err());
    }

    #[test]
    fn identical_bytes_imported_from_memory_do_not_bind_to_an_unrelated_path() {
        let folder = Folder::new();
        let bytes = include_bytes!("../../../examples/recipes/Aureole.craftplugin");
        let path = folder.original(bytes);
        let mut review = Review::default();
        for from_file in [true, false] {
            if from_file {
                review.import_file(&path).unwrap();
            } else {
                review.import(bytes).unwrap();
            }
            let offer = review.offer_for(crate::Adapter::EffectLayerV17).unwrap();
            let grant = review.enable(&offer, ()).unwrap();
            fs::write(&path, CARD).unwrap();
            assert_eq!(grant.finish(&review, &()).is_err(), from_file);
            assert_eq!(offer.is_current(&review), !from_file);
            assert_eq!(review.offer_for(crate::Adapter::EffectLayerV17).is_err(), from_file);
        }
    }

    #[test]
    fn cancellation_wrong_digest_and_changed_input_leave_no_copy() {
        let folder = Folder::new();
        let source = folder.original(CARD);
        drop(folder.inspect(Action::Stage, &source));
        assert!(folder.inspect(Action::Stage, &source).confirm("wrong").is_err());
        let proposal = folder.inspect(Action::Stage, &source);
        fs::write(&source, LIGHT).unwrap();
        assert!(proposal.confirm(&package_digest(CARD)).is_err());
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
        assert_eq!(fs::read(source).unwrap(), LIGHT);
    }

    #[test]
    fn occupied_target_and_imitation_name_are_preserved() {
        let folder = Folder::new();
        let original = folder.original(CARD);
        let proposal = folder.inspect(Action::Stage, &original);
        let destination = proposal.summary().destination.clone();
        fs::write(&destination, CARD).unwrap();
        assert!(proposal.confirm(&package_digest(CARD)).is_err());
        assert!(Proposal::inspect(Action::Retire, &destination, &folder.0).is_err());
        assert_eq!(fs::read(destination).unwrap(), CARD);
    }

    #[test]
    fn restore_refuses_both_a_new_collision_and_modified_retired_bytes() {
        let folder = Folder::new();
        let original = folder.original(CARD);
        let staged = confirm(folder.inspect(Action::Stage, &original));
        let retired = confirm(folder.inspect(Action::Retire, &staged.destination));
        let proposal = folder.inspect(Action::Restore, &retired.destination);
        fs::write(&staged.destination, LIGHT).unwrap();
        assert!(proposal.confirm(&retired.digest).is_err());
        assert_eq!(fs::read(&staged.destination).unwrap(), LIGHT);
        fs::remove_file(&staged.destination).unwrap();
        let proposal = folder.inspect(Action::Restore, &retired.destination);
        fs::write(&retired.destination, LIGHT).unwrap();
        assert!(proposal.confirm(&retired.digest).is_err());
        assert!(!staged.destination.exists());
        assert_eq!(fs::read(original).unwrap(), CARD);
    }

    #[cfg(unix)]
    #[test]
    fn links_cannot_redirect_reads_or_publication() {
        use std::os::unix::fs::symlink;
        let folder = Folder::new();
        let original = folder.original(CARD);
        let alias = folder.0.join("alias");
        symlink(&folder.0, &alias).unwrap();
        assert!(Proposal::inspect(Action::Stage, &original, &alias).is_err());
        let proposal = folder.inspect(Action::Stage, &original);
        let destination = proposal.summary().destination.clone();
        symlink(&original, &destination).unwrap();
        assert!(Proposal::inspect(Action::Stage, &destination, &folder.0).is_err());
        assert!(proposal.confirm(&package_digest(CARD)).is_err());
        assert_eq!(fs::read_link(destination).unwrap(), original);
    }
}
