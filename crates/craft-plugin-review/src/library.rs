//! Offline discovery. A list entry is descriptive only. A fresh import starts Off.
use crate::{Capabilities, PreviewTask, Review, ReviewedPackage, Status, adapter::Surface, read_package};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::atomic::Ordering,
};

pub mod panel;
pub use panel::Action;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Host {
    EffectCraft,
    FilmCraft,
    PhotoCraft,
    Studio,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Route {
    Layer,
    Clip,
    Dialogue,
    Selection,
    Card,
    Receipt,
    Tool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Target {
    pub host: Host,
    pub route: Route,
    pub menu: String,
    pub selection: String,
    pub refusal: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Descriptor {
    pub status: Status,
    pub title: String,
    pub operation: String,
    pub permission: String,
    pub detail: String,
    pub targets: Vec<Target>,
}

impl Review {
    pub fn descriptor(&self) -> Result<Descriptor, String> {
        let import = self.0.as_ref().ok_or("Open a package first.")?;
        let status = import.status();
        let title = status.id.rsplit('.').next().unwrap_or(&status.id).replace(['-', '_'], " ");
        match &import.package {
            ReviewedPackage::Tool { tool, .. } => Ok(Descriptor {
                title: tool.title.clone(),
                status,
                operation: tool.command.name().into(),
                permission: tool.command.permission().into(),
                detail: "One native operation · review each input before enabling".into(),
                targets: tool.command.targets(),
            }),
            ReviewedPackage::Card { card, .. } => {
                let targets = [
                    (Host::EffectCraft, "Effect → Plugin Package…", "One precomposition with published text and a static checkbox."),
                    (Host::FilmCraft, "Clip → Fill Template…", "One placed template graphic with text and layer visibility controls."),
                    (Host::PhotoCraft, "Filter → Plugins → Plugin Package…", "One still RGB document with text and visibility variables."),
                ]
                .into_iter()
                .map(|(host, menu, selection)| Target { host, route: Route::Card, menu: menu.into(), selection: selection.into(), refusal: None })
                .collect();
                Ok(Descriptor {
                    status,
                    title: card.title.clone(),
                    operation: "Card".into(),
                    targets,
                    permission: "Edit two mapped fields on one target.".into(),
                    detail: format!(
                        "{} · up to {} bytes · {} · {}",
                        card.headline.label,
                        card.headline.max_bytes,
                        card.badge.label,
                        if card.badge.default { "shown" } else { "hidden" }
                    ),
                })
            }
            ReviewedPackage::Glow(_) => Ok(Descriptor {
                title,
                status,
                operation: "Glow receipt".into(),
                permission: "Inspect only".into(),
                detail: "Receipt comparison only. Choose a Grade optical stack for an editable glow.".into(),
                targets: vec![Target {
                    host: Host::Studio,
                    route: Route::Receipt,
                    menu: "Package library".into(),
                    selection: "No document".into(),
                    refusal: None,
                }],
            }),
            ReviewedPackage::Recipe { .. } | ReviewedPackage::Reference { .. } => {
                let op = self.operation().ok_or("Missing operation.")?;
                let offer = self.offer_with(op, Capabilities::ALL)?;
                let targets = offer
                    .destinations()
                    .into_iter()
                    .map(|d| {
                        let (host, route) = match d.adapter.surface() {
                            Surface::Layer => (Host::EffectCraft, Route::Layer),
                            Surface::Clip => (Host::FilmCraft, Route::Clip),
                            Surface::DialoguePicker => (Host::FilmCraft, Route::Dialogue),
                            Surface::Selection => (Host::PhotoCraft, Route::Selection),
                        };
                        Target { host, route, menu: d.menu.into(), selection: d.selection.into(), refusal: d.compatible.err() }
                    })
                    .collect();
                let mut detail = match &import.package {
                    ReviewedPackage::Recipe { recipe, .. } => {
                        format!("API {}.{} · {} controls · {} colors", recipe.api[0], recipe.api[1], offer.controls.len(), offer.colors.len())
                    }
                    _ => "Bundled reference".into(),
                };
                if let Some(summary) = offer.field_summary() {
                    detail.push_str(" · ");
                    detail.push_str(summary);
                }
                Ok(Descriptor { status, title, operation: op.name().into(), permission: offer.permission.into(), detail, targets })
            }
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Entry {
    pub path: PathBuf,
    pub descriptor: Descriptor,
    pub conflict: bool,
}

impl Entry {
    pub fn target(&self, host: Host) -> Result<&Target, String> {
        self.check_conflict()?;
        let target = self.descriptor.targets.iter().find(|t| t.host == host).ok_or_else(|| {
            if self.descriptor.operation == "Glow receipt" {
                self.descriptor.detail.clone()
            } else {
                format!("{} does not have a handler in {host:?}.", self.descriptor.operation)
            }
        })?;
        match &target.refusal {
            Some(reason) => Err(reason.clone()),
            None => Ok(target),
        }
    }

    fn check_conflict(&self) -> Result<(), String> {
        if self.conflict {
            return Err("Different files share this ID and version. Move one out of the folder or increment its version, then refresh.".into());
        }
        Ok(())
    }

    pub fn read(&self) -> Result<Vec<u8>, String> {
        self.check_conflict()?;
        let bytes = read_package(&self.path)?;
        if crate::package_digest(&bytes) != self.descriptor.status.digest {
            return Err("This file changed. Refresh and review its new contents.".into());
        }
        Ok(bytes)
    }

    pub fn open(&self, review: &mut Review) -> Result<Status, String> {
        review.clear();
        review.import(&self.read()?)
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Catalog {
    pub entries: Vec<Entry>,
    pub rejected: Vec<(PathBuf, String)>,
}

impl Catalog {
    /// Inspect one user-selected directory. Refuse truncation rather than silently missing a conflict.
    pub fn scan(folder: &Path, stopped: impl Fn() -> bool) -> Result<Self, String> {
        if !folder.symlink_metadata().map_err(|e| e.to_string())?.is_dir() {
            return Err("Select a local directory, not a link.".into());
        }
        let mut files = Vec::new();
        for (i, item) in fs::read_dir(folder).map_err(|e| e.to_string())?.enumerate() {
            if stopped() {
                return Err("Scan cancelled.".into());
            }
            if i >= 1024 {
                return Err("Select a smaller folder with at most 1,024 entries.".into());
            }
            let path = item.map_err(|e| e.to_string())?.path();
            if path.extension().is_some_and(|s| s.eq_ignore_ascii_case("craftplugin")) {
                if files.len() >= 256 {
                    return Err("Select a folder with at most 256 packages.".into());
                }
                files.push(path);
            }
        }
        files.sort_unstable();
        let mut catalog = Self::default();
        let mut groups = BTreeMap::new();
        let mut review = Review::default();
        for path in files {
            if stopped() {
                return Err("Scan cancelled.".into());
            }
            match review.import_file(&path).and_then(|_| review.descriptor()) {
                Ok(descriptor) => {
                    let s = &descriptor.status;
                    let key = (s.id.clone(), s.version);
                    let index = catalog.entries.len();
                    let first = *groups.entry(key).or_insert(index);
                    let conflict = first != index && catalog.entries[first].descriptor.status.digest != s.digest;
                    if conflict {
                        catalog.entries[first].conflict = true;
                    }
                    catalog.entries.push(Entry { path, descriptor, conflict });
                }
                Err(reason) => catalog.rejected.push((path, reason)),
            }
        }
        // Propagate conflicts to every byte-identical copy, including earlier ones.
        for i in 0..catalog.entries.len() {
            let s = &catalog.entries[i].descriptor.status;
            let first = groups[&(s.id.clone(), s.version)];
            catalog.entries[i].conflict = catalog.entries[first].conflict;
        }
        if stopped() {
            return Err("Scan cancelled.".into());
        }
        Ok(catalog)
    }
}

#[derive(Default, Debug)]
pub struct Library {
    folder: Option<PathBuf>,
    job: Option<PreviewTask<Catalog>>,
    report: Option<Catalog>,
    error: Option<String>,
    pub query: String,
    pub cursor: Option<usize>,
    pub only_favorites: bool,
    pub favorites: BTreeSet<String>,
}

impl Library {
    pub fn start(&mut self, folder: PathBuf) -> Result<(), String> {
        self.job = None;
        self.report = None;
        self.error = None;
        self.cursor = None;
        self.folder = Some(folder.clone());
        match PreviewTask::start_interruptible(move |stop| Catalog::scan(&folder, || stop.load(Ordering::Acquire)), || {}) {
            Ok(job) => {
                self.job = Some(job);
                Ok(())
            }
            Err(e) => {
                self.error = Some(e.clone());
                Err(e)
            }
        }
    }
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
    pub fn poll(&mut self) -> bool {
        if let Some(result) = self.job.as_ref().and_then(PreviewTask::poll) {
            self.job = None;
            match result {
                Ok(catalog) => self.report = Some(catalog),
                Err(e) => self.error = Some(e),
            }
        }
        self.busy()
    }
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    pub fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }
    pub fn report(&self) -> Option<&Catalog> {
        self.report.as_ref()
    }
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{card::Card, reference::Reference};

    #[test]
    fn references_expose_only_real_routes_without_author_mode() {
        for &op in Reference::ALL {
            let mut review = Review::default();
            review.import(op.bundled()).unwrap();
            let d = review.descriptor().unwrap();
            assert!(!d.status.enabled);
            assert_eq!(d.operation, op.name());
            assert!(d.targets.iter().any(|t| t.refusal.is_none()));
            for target in d.targets {
                assert_eq!(target.host == Host::PhotoCraft, target.route == Route::Selection);
                assert_eq!(target.host == Host::EffectCraft, target.route == Route::Layer);
            }
        }
    }

    #[test]
    fn replaced_conflicting_and_missing_entries_retire_prior_consent() {
        let mut review = Review::default();
        review.import(&Card::guest().pack().unwrap()).unwrap();
        let descriptor = review.descriptor().unwrap();
        let mut entry =
            Entry { descriptor, path: Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/cards/LeagueScore.craftplugin"), conflict: false };
        for action in 0..3 {
            let card = Card::guest();
            review.import(&card.pack().unwrap()).unwrap();
            let grant = review.enable_card(&review.card_offer().unwrap(), 1).unwrap();
            if action == 1 {
                entry.conflict = true;
            }
            if action == 2 {
                entry.conflict = false;
                entry.path = PathBuf::new();
            }
            assert!(entry.open(&mut review).is_err());
            assert!(review.status().is_none());
            assert!(grant.cancellation().is_cancelled());
        }
    }

    #[test]
    fn static_card_folder_exposes_three_targets_and_obeys_cancellation() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/cards");
        assert!(Catalog::scan(&dir, || true).is_err());
        let catalog = Catalog::scan(&dir, || false).unwrap();
        assert!(catalog.rejected.is_empty());
        assert!(catalog.entries.len() >= 3);
        for entry in catalog.entries {
            for host in [Host::EffectCraft, Host::FilmCraft, Host::PhotoCraft] {
                assert_eq!(entry.target(host).unwrap().route, Route::Card);
            }
            assert_eq!(entry.open(&mut Review::default()).unwrap(), entry.descriptor.status);
        }
    }
}
