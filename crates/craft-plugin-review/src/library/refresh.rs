//! Compare one previously selected row after an explicit rescan. These are
//! display facts only. No grant, file handle or executable draft is retained.
use super::{Catalog, Entry, Library, Scan};

#[derive(Debug)]
pub struct Refresh {
    pub summary: String,
    pub details: Vec<String>,
}

fn compare(before: Entry, report: &Catalog) -> (Option<usize>, Refresh) {
    let id = &before.descriptor.status.id;
    let mut matches = report.entries.iter().enumerate().filter(|(_, next)| {
        next.path == before.path && next.descriptor.status.id == *id && next.suite.as_ref().map(|s| &s.id) == before.suite.as_ref().map(|s| &s.id)
    });
    let Some((index, next)) = matches.next() else {
        let reason = report.rejected.iter().find(|(path, _)| path == &before.path).map(|(_, reason)| reason.clone());
        return (
            None,
            Refresh {
                summary: format!("Could not find {id} in its previous file. Select a package to review."),
                details: reason.into_iter().collect(),
            },
        );
    };
    if matches.next().is_some() || next.conflict {
        return (
            None,
            Refresh { summary: format!("Conflicting builds for {id}. Resolve the conflict and refresh before reviewing."), details: Vec::new() },
        );
    }
    let member_changed = before.descriptor.status.digest != next.descriptor.status.digest;
    let suite_changed = before.suite.as_ref().map(|s| &s.digest) != next.suite.as_ref().map(|s| &s.digest);
    let mut details = Vec::new();
    let summary = if member_changed {
        let same = before.descriptor.status.version == next.descriptor.status.version;
        let diff = crate::update::entry(Some(before.descriptor), Some(next.descriptor.clone()));
        details = diff.lines();
        let id = &next.descriptor.status.id;
        if same {
            format!("{id} changed without a version bump. Review the new bytes and access.")
        } else {
            format!("Version changed for {id}. Check the changes before review.")
        }
    } else if suite_changed {
        format!("The suite containing {id} changed. This member is unchanged. Review it again to continue.")
    } else {
        format!("{id} is unchanged. Refresh did not grant access.")
    };
    if suite_changed && let (Some(old), Some(new)) = (&before.suite, &next.suite) {
        details.push(format!("Suite {} · {} → {}", old.id, old.digest, new.digest));
    }
    (Some(index), Refresh { summary, details })
}

impl Library {
    /// Refresh the same folder only. A new folder choice starts with no prior selection.
    pub fn refresh(&mut self) -> Result<(), String> {
        if self.busy() {
            return Err("Wait for the folder scan to finish.".into());
        }
        let folder = self.folder.clone().ok_or("Choose a folder first.")?;
        let before = self.previous_selection();
        let require_choice = self.require_choice;
        let result = self.start(folder);
        // Keep the old descriptor on slot refusal, cancellation or scan error.
        // Only a successful comparison or a new folder can retire it.
        self.refresh_from = before;
        self.require_choice = require_choice;
        result
    }

    fn previous_selection(&mut self) -> Option<Box<Entry>> {
        self.refresh_from.take().or_else(|| self.report()?.entries.get(self.cursor?).cloned().map(Box::new))
    }

    /// Never choose an unrelated first row after losing a selected source.
    pub fn needs_selection(&self) -> bool {
        self.require_choice
    }

    #[doc(hidden)]
    pub fn select_row(&mut self, index: usize) {
        self.cursor = Some(index);
        self.require_choice = false;
    }

    pub(super) fn accept_scan(&mut self, scan: Scan) {
        if let Some(previous) = self.refresh_from.take() {
            self.cursor = None;
            self.require_choice = true;
            let (index, mut status) = compare(*previous, &scan.catalog);
            if let Some(index) = index {
                if self.sorted_matches(&scan.catalog.entries).contains(&index) {
                    self.select_row(index);
                } else {
                    status.summary.push_str(" Clear filters to see the entry.");
                }
            }
            self.refreshed = Some(status);
        }
        self.rows = None;
        self.report = Some(scan);
    }

    /// Computed once, from two bounded metadata snapshots. No filesystem work on repaint.
    pub fn refresh_report(&self) -> Option<&Refresh> {
        self.refreshed.as_ref()
    }

    pub fn dismiss_refresh(&mut self) {
        self.refreshed = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{Host, Illustration, Origin};
    use std::path::Path;

    fn source() -> Entry {
        super::super::inspect_file(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/tools/VoiceLift.craftplugin")).unwrap().remove(0).0
    }

    fn next(entries: Vec<Entry>) -> Scan {
        Scan { illustrations: entries.iter().map(|_| Illustration::None).collect(), catalog: Catalog { entries, rejected: vec![] } }
    }

    #[test]
    fn retry_keeps_one_old_descriptor_without_exposing_a_partial_scan() {
        let row = source();
        let mut other = row.clone();
        other.path.set_file_name("renamed.craftplugin");
        let mut library = Library { refresh_from: Some(Box::new(row)), error: Some("Cancelled".into()), ..Default::default() };
        assert!(library.display_rows().is_empty());
        let before = library.previous_selection().unwrap();
        library.refresh_from = Some(before);
        library.accept_scan(next(vec![other]));
        assert!(library.needs_selection());
        assert!(library.cursor.is_none() && library.refresh_from.is_none());
        assert!(library.refresh_report().unwrap().summary.contains("previous file"));
        library.clear();
        assert!(!library.needs_selection());
    }

    #[test]
    fn refresh_follows_exact_path_and_id_instead_of_an_index_or_alias() {
        let prior = source();
        let mut changed = prior.clone();
        changed.descriptor.status.digest = "2".repeat(64);
        changed.descriptor.permission = "Different access".into();
        let mut other = prior.clone();
        other.path.set_file_name("other.craftplugin");
        let mut library = Library { cursor: Some(0), report: Some(next(vec![prior.clone()])), ..Default::default() };
        library.save_alias("sound", Host::FilmCraft, &[]).unwrap();
        library.refresh_from = Some(Box::new(prior));
        library.cursor = None;
        library.accept_scan(next(vec![other, changed]));
        assert_eq!(library.cursor, Some(1));
        assert!(!library.needs_selection());
        let change = library.refresh_report().unwrap();
        assert!(change.summary.contains("without a version bump"));
        assert!(change.details.iter().any(|s| s.contains("Different access")));
        assert!(library.resolve_alias("sound", Host::FilmCraft, &[]).is_err());
        library.dismiss_refresh();
        assert!(library.refresh_report().is_none());
        assert!(library.has_aliases());
    }

    #[test]
    fn suite_only_change_is_visible_and_cannot_retarget_to_another_suite() {
        let mut row = source();
        row.suite = Some(Origin { id: "studio.example.show".into(), version: [1, 0, 0], digest: "a".repeat(64) });
        let mut catalog = next(vec![row.clone()]).catalog;
        catalog.entries[0].suite.as_mut().unwrap().digest = "b".repeat(64);
        let (cursor, notice) = compare(row.clone(), &catalog);
        assert_eq!(cursor, Some(0));
        assert!(notice.summary.contains("member is unchanged"));
        assert!(notice.details[0].contains(&"b".repeat(64)));
        catalog.entries[0].suite.as_mut().unwrap().id.push_str(".new");
        assert!(compare(row.clone(), &catalog).0.is_none());
        catalog.entries[0].suite = None;
        assert!(compare(row, &catalog).0.is_none());
    }

    #[test]
    fn conflict_or_missing_file_never_selects_a_replacement_and_filters_survive() {
        let row = source();
        let mut changed = row.clone();
        changed.descriptor.status.version[0] += 1;
        changed.descriptor.status.digest = "7".repeat(64);
        changed.conflict = true;
        let (index, report) = compare(row.clone(), &next(vec![changed.clone()]).catalog);
        assert!(index.is_none() && report.summary.contains("Conflict"));
        let mut catalog = Catalog::default();
        catalog.rejected.push((row.path.clone(), "Malformed".into()));
        let (index, report) = compare(row.clone(), &catalog);
        assert!(index.is_none());
        assert_eq!(report.details, ["Malformed"]);
        changed.conflict = false;
        let mut library = Library { only_favorites: true, ..Default::default() };
        library.favorites.insert(row.descriptor.status.digest.clone());
        library.refresh_from = Some(Box::new(row));
        library.accept_scan(next(vec![changed]));
        assert!(library.only_favorites && library.cursor.is_none());
        assert!(library.refresh_report().unwrap().summary.contains("Clear filters"));
        library.dismiss_refresh();
        library.only_favorites = false;
        let visible = library.display_rows();
        assert!(!visible.is_empty() && library.needs_selection());
        library.select_row(visible[0]);
        assert!(!library.needs_selection());
        library.clear();
        assert!(library.refresh_report().is_none());
    }
}
