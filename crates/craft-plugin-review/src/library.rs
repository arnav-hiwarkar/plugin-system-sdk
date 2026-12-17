//! Offline discovery. A list entry is descriptive only. A fresh import starts Off.
use crate::contract::Contract;
use crate::{Capabilities, PreviewTask, Review, ReviewedPackage, Status, adapter::Surface, read_package};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

pub mod panel;
mod refresh;
pub use panel::Action;
pub use refresh::Refresh;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, serde::Deserialize)]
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
    Audio,
    Pauses,
    Generator,
    Inspection,
    Cues,
    Transition,
    Repair,
    Snapshot,
    Delivery,
    Curves,
}

impl Route {
    /// A generic host picker may review any tool. A dedicated editor accepts only its own packages.
    pub fn accepts(self, offered: Self) -> bool {
        self == offered
            || (self == Self::Tool
                && matches!(
                    offered,
                    Self::Audio
                        | Self::Generator
                        | Self::Inspection
                        | Self::Pauses
                        | Self::Cues
                        | Self::Transition
                        | Self::Repair
                        | Self::Snapshot
                        | Self::Delivery
                        | Self::Curves
                ))
    }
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
    pub contract: Contract,
    pub status: Status,
    pub title: String,
    pub operation: String,
    pub permission: String,
    pub detail: String,
    pub targets: Vec<Target>,
}

#[derive(Debug, Default)]
pub enum Illustration {
    Card {
        headline: String,
        badge: Option<String>,
    },
    Wipe {
        slant: f32,
        reverse: bool,
        softness: f32,
    },
    Defaults {
        colors: Vec<[u8; 3]>,
        levels: Vec<(String, f32)>,
    },
    #[default]
    None,
}

impl Illustration {
    fn defaults(offer: &crate::Offer) -> Self {
        let colors: Vec<_> = offer.colors.iter().take(6).map(|c| c.default.map(|v| (v * 255.).round() as u8)).collect();
        let levels: Vec<_> = offer
            .controls
            .iter()
            .take(3)
            .filter_map(|c| {
                let fraction = (c.default - c.min) / (c.max - c.min);
                (c.max > c.min && fraction.is_finite()).then(|| (c.label.chars().take(32).collect(), fraction.clamp(0., 1.)))
            })
            .collect();
        if colors.is_empty() && levels.is_empty() { Self::None } else { Self::Defaults { colors, levels } }
    }
}

impl Review {
    pub fn descriptor(&self) -> Result<Descriptor, String> {
        self.describe(&mut Illustration::None)
    }

    pub(crate) fn describe(&self, illustration: &mut Illustration) -> Result<Descriptor, String> {
        let import = self.0.as_ref().ok_or("Open a package first.")?;
        let status = import.status();
        let title = status.id.rsplit('.').next().unwrap_or(&status.id).replace(['-', '_'], " ");
        match &import.package {
            ReviewedPackage::Tool { tool, .. } => {
                if let crate::tool::Command::Wipe(w) = &tool.command {
                    *illustration = Illustration::Wipe { slant: w.slant, reverse: w.reverse, softness: w.softness };
                }
                Ok(Descriptor {
                    contract: Contract::tool(&tool.command),
                    title: tool.title.clone(),
                    status,
                    operation: tool.command.name().into(),
                    permission: tool.command.permission().into(),
                    detail: if matches!(&tool.command, crate::tool::Command::Inspect(_)) {
                        "Read-only · no document changes or file access"
                    } else {
                        "One native operation · review each input before enabling"
                    }
                    .into(),
                    targets: tool.command.targets(),
                })
            }
            ReviewedPackage::Card { card, .. } => {
                *illustration = Illustration::Card {
                    headline: card.headline.default.chars().take(64).collect(),
                    badge: card.badge.default.then(|| card.badge.label.clone()),
                };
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
                    contract: Contract::card(),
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
                contract: Contract::receipt(),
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
                *illustration = Illustration::defaults(&offer);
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
                let api = match &import.package {
                    ReviewedPackage::Recipe { recipe, .. } => Some(recipe.api),
                    _ => None,
                };
                let contract = Contract::recipe(op, offer.required, api);
                Ok(Descriptor { contract, status, title, operation: op.name().into(), permission: offer.permission.into(), detail, targets })
            }
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Origin {
    pub id: String,
    pub version: [u32; 3],
    pub digest: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Entry {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suite: Option<Origin>,
    pub path: PathBuf,
    pub descriptor: Descriptor,
    pub conflict: bool,
}

impl Entry {
    pub fn target(&self, host: Host) -> Result<&Target, String> {
        self.check_conflict()?;
        self.descriptor.target(host)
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
        let bytes = if let Some(origin) = &self.suite {
            if crate::package_digest(&bytes) != origin.digest {
                return Err("This suite changed. Refresh and review the current entries.".into());
            }
            crate::suite::Suite::read(&bytes)?.member(&self.descriptor.status.id)?.to_vec()
        } else {
            bytes
        };
        if crate::package_digest(&bytes) != self.descriptor.status.digest {
            return Err("This file changed. Refresh and review its new contents.".into());
        }
        Ok(bytes)
    }

    pub fn open(&self, review: &mut Review) -> Result<Status, String> {
        review.clear();
        let bytes = self.read().inspect_err(|_| review.2.record(crate::events::Kind::ImportRefused))?;
        review.import_from(&self.path, &bytes, self.suite.as_ref().map(|s| s.digest.as_str()))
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
        Self::scan_with(folder, stopped, |_| {}, |_| {})
    }

    fn scan_with(folder: &Path, stopped: impl Fn() -> bool, mut collect: impl FnMut(Illustration), checked: impl Fn(usize)) -> Result<Self, String> {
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
        let mut seen = BTreeMap::new();
        let mut conflicts = BTreeSet::new();
        let mut register = |id: &str, version: [u32; 3], digest: &str| {
            let key = (id.to_owned(), version);
            if seen.insert(key.clone(), digest.to_owned()).is_some_and(|old| old != digest) {
                conflicts.insert(key);
            }
        };
        for (index, path) in files.into_iter().enumerate() {
            if stopped() {
                return Err("Scan cancelled.".into());
            }
            let inspected = inspect_file(&path);
            checked(index + 1);
            let found = match inspected {
                Ok(found) => found,
                Err(reason) => {
                    catalog.rejected.push((path, reason));
                    continue;
                }
            };
            if catalog.entries.len() + found.len() > 1024 {
                return Err("Select a smaller folder with at most 1,024 independent entries.".into());
            }
            for (entry, illustration) in found {
                if let Some(origin) = &entry.suite {
                    register(&origin.id, origin.version, &origin.digest);
                }
                let s = &entry.descriptor.status;
                register(&s.id, s.version, &s.digest);
                collect(illustration);
                catalog.entries.push(entry);
            }
        }
        for entry in &mut catalog.entries {
            let s = &entry.descriptor.status;
            entry.conflict = conflicts.contains(&(s.id.clone(), s.version))
                || entry.suite.as_ref().is_some_and(|o| conflicts.contains(&(o.id.clone(), o.version)));
        }
        if stopped() {
            return Err("Scan cancelled.".into());
        }
        Ok(catalog)
    }
}

fn inspect_file(path: &Path) -> Result<Vec<(Entry, Illustration)>, String> {
    let bytes = read_package(path)?;
    if !crate::suite::is_suite(&bytes) {
        let mut review = Review::default();
        review.import(&bytes)?;
        let mut illustration = Illustration::None;
        let descriptor = review.describe(&mut illustration)?;
        return Ok(vec![(Entry { path: path.to_owned(), descriptor, suite: None, conflict: false }, illustration)]);
    }
    let mut illustrations = Vec::new();
    let suite = crate::suite::Suite::inspect(&bytes, |sample| illustrations.push(sample))?;
    let title = suite.title.clone();
    let origin = Origin { id: suite.id.clone(), version: suite.version, digest: suite.digest.clone() };
    Ok(suite
        .into_entries()
        .into_iter()
        .zip(illustrations)
        .map(|(mut descriptor, sample)| {
            descriptor.detail = format!("{} · {} · {}", title, origin.id, descriptor.detail);
            (Entry { path: path.to_owned(), descriptor, suite: Some(origin.clone()), conflict: false }, sample)
        })
        .collect())
}

#[derive(Debug)]
struct Scan {
    catalog: Catalog,
    illustrations: Vec<Illustration>,
}

impl Scan {
    fn read(folder: &Path, stopped: impl Fn() -> bool, checked: &AtomicUsize) -> Result<Self, String> {
        let mut illustrations = Vec::new();
        let catalog = Catalog::scan_with(folder, stopped, |item| illustrations.push(item), |n| checked.store(n, Ordering::Relaxed))?;
        Ok(Self { catalog, illustrations })
    }
}

#[derive(Debug)]
pub struct Alias {
    suite_digest: Option<String>,
    pub name: String,
    pub path: PathBuf,
    pub id: String,
    pub version: [u32; 3],
    pub digest: String,
}

#[derive(Default, Debug)]
pub struct Library {
    folder: Option<PathBuf>,
    job: Option<PreviewTask<Scan>>,
    checked: Arc<AtomicUsize>,
    rows: Option<panel::Listing>,
    report: Option<Scan>,
    refresh_from: Option<Box<Entry>>,
    refreshed: Option<Refresh>,
    aliases: BTreeMap<String, Alias>,
    pub alias_query: String,
    pub alias_name: String,
    pub alias_message: Option<String>,
    error: Option<String>,
    pub query: String,
    pub cursor: Option<usize>,
    pub only_favorites: bool,
    pub favorites: BTreeSet<String>,
}

impl Library {
    pub fn start(&mut self, folder: PathBuf) -> Result<(), String> {
        self.alias_name.clear();
        self.alias_message = None;
        self.job = None;
        self.report = None;
        self.rows = None;
        self.refresh_from = None;
        self.refreshed = None;
        self.error = None;
        self.cursor = None;
        self.folder = Some(folder.clone());
        // Never let a worker from a replaced scan report progress on the new folder.
        self.checked = Arc::default();
        let checked = self.checked.clone();
        match PreviewTask::start_interruptible(move |stop| Scan::read(&folder, || stop.load(Ordering::Acquire), &checked), || {}) {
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
    pub fn checked_files(&self) -> usize {
        self.checked.load(Ordering::Relaxed)
    }

    /// Cancel the worker and discard any pending result. Never return an
    /// incomplete catalogue with unresolved conflicts to a picker.
    pub fn cancel_scan(&mut self) {
        if self.job.take().is_some() {
            self.refresh_from = None;
            self.error = Some("Scan cancelled. Refresh to check the folder again.".into());
        }
    }

    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
    pub fn poll(&mut self) -> bool {
        if let Some(result) = self.job.as_ref().and_then(PreviewTask::poll) {
            self.job = None;
            match result {
                Ok(scan) => self.accept_scan(scan),
                Err(e) => {
                    self.refresh_from = None;
                    self.error = Some(e);
                }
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
        self.report.as_ref().map(|scan| &scan.catalog)
    }
    pub fn illustration(&self, index: usize) -> Option<&Illustration> {
        self.report.as_ref()?.illustrations.get(index)
    }
    pub fn save_alias(&mut self, name: &str, host: Host, routes: &[Route]) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty()
            || name.chars().count() > 48
            || name.chars().any(|c| c.is_control() || matches!(c,'\u{2028}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        {
            return Err("Use a single line of 1–48 visible characters.".into());
        }
        let key = name.to_lowercase();
        if self.aliases.contains_key(&key) {
            return Err("That action already exists. Remove it before assigning the name again.".into());
        }
        if self.aliases.len() >= 32 {
            return Err("Remove an action before adding more than 32.".into());
        }
        let entry = self.report().and_then(|r| r.entries.get(self.cursor?)).ok_or("Select a package first.")?;
        entry.panel_eligibility(host, routes)?;
        let s = &entry.descriptor.status;
        let alias = Alias {
            suite_digest: entry.suite.as_ref().map(|o| o.digest.clone()),
            name: name.into(),
            path: entry.path.clone(),
            id: s.id.clone(),
            version: s.version,
            digest: s.digest.clone(),
        };
        self.aliases.insert(key, alias);
        Ok(())
    }
    pub fn remove_alias(&mut self, name: &str) {
        self.aliases.remove(&name.trim().to_lowercase());
    }
    pub fn has_aliases(&self) -> bool {
        !self.aliases.is_empty()
    }
    pub fn keyboard_alias(&self) -> Option<&Alias> {
        let key = self.alias_query.trim().to_lowercase();
        if key.is_empty() {
            return None;
        }
        if let Some(alias) = self.aliases.get(&key) {
            return Some(alias);
        }
        let matches = self.matching_aliases();
        match matches.as_slice() {
            [alias] => Some(*alias),
            _ => None,
        }
    }
    pub fn matching_aliases(&self) -> Vec<&Alias> {
        let query = self.alias_query.trim().to_lowercase();
        let mut found: Vec<_> = self.aliases.iter().filter(|(key, _)| key.contains(&query)).map(|(_, alias)| alias).collect();
        found.sort_by_key(|a| a.name.to_lowercase() != query);
        found
    }
    pub fn resolve_alias(&self, name: &str, host: Host, routes: &[Route]) -> Result<&Entry, String> {
        let alias = self.aliases.get(&name.trim().to_lowercase()).ok_or("Unknown action.")?;
        let entry = self
            .report()
            .and_then(|r| r.entries.iter().find(|e| e.path == alias.path && e.descriptor.status.id == alias.id))
            .ok_or("Package missing. Restore the original file and refresh, or remove this action.")?;
        let s = &entry.descriptor.status;
        if entry.suite.as_ref().map(|o| &o.digest) != alias.suite_digest.as_ref()
            || s.digest != alias.digest
            || s.id != alias.id
            || s.version != alias.version
        {
            return Err("Package changed. Remove this action and select the new package to save it again.".into());
        }
        entry.panel_eligibility(host, routes)?;
        Ok(entry)
    }
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{card::Card, reference::Reference};

    fn cards() -> Scan {
        Scan::read(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/cards"), || false, &AtomicUsize::new(0)).unwrap()
    }

    #[test]
    fn cancel_mid_scan_returns_no_partial_catalogue() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/cards");
        let checked = AtomicUsize::new(0);
        let result = Scan::read(&folder, || checked.load(Ordering::Relaxed) > 0, &checked);
        assert_eq!(result.unwrap_err(), "Scan cancelled.");
        assert_eq!(checked.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn rescanning_or_editing_filters_retires_the_cached_display_order() {
        let mut library = Library::default();
        library.accept_scan(cards());
        let rows = library.display_rows();
        assert!(Arc::ptr_eq(&rows, &library.display_rows()));
        let order = rows.to_vec();
        library.only_favorites = true;
        assert!(library.display_rows().is_empty());
        let digest = library.report().unwrap().entries[rows[1]].descriptor.status.digest.clone();
        library.favorites.insert(digest);
        assert_eq!(library.display_rows().as_ref(), &[rows[1]]);
        library.query = "no.such.entry".into();
        assert!(library.display_rows().is_empty());
        library.query.clear();
        library.favorites.clear();
        library.only_favorites = false;
        let before = library.display_rows();
        assert_eq!(before.as_ref(), order.as_slice());
        library.accept_scan(cards());
        assert!(!Arc::ptr_eq(&before, &library.display_rows()));
        library.clear();
        assert!(library.display_rows().is_empty());
    }

    #[test]
    fn actions_search_exact_or_unique_and_open_off_after_refresh() {
        let mut library = Library { report: Some(cards()), cursor: Some(1), ..Library::default() };
        let host = Host::EffectCraft;
        let routes = &[Route::Card];
        let selected = library.report().unwrap().entries[1].clone();
        assert!(library.save_alias("   ", host, routes).is_err());
        assert!(library.save_alias(&"a".repeat(49), host, routes).is_err());
        assert!(library.save_alias("Title", host, &[Route::Layer]).is_err());
        library.save_alias(" Title ", host, routes).unwrap();
        library.cursor = Some(0);
        assert!(library.save_alias("TITLE", host, routes).is_err());
        library.save_alias("Title alternate", host, routes).unwrap();
        library.alias_query = "tit".into();
        assert!(library.keyboard_alias().is_none());
        library.alias_query = "Alter".into();
        assert_eq!(library.keyboard_alias().unwrap().name, "Title alternate");
        library.alias_query = "TITLE".into();
        library.report = Some(cards());
        let name = &library.keyboard_alias().unwrap().name;
        let entry = library.resolve_alias(name, host, routes).unwrap();
        assert_eq!(entry.path, selected.path);
        assert!(library.resolve_alias(name, host, &[Route::Layer]).is_err());
        let mut review = Review::default();
        entry.open(&mut review).unwrap();
        let grant = review.enable_card(&review.card_offer().unwrap(), 1).unwrap();
        assert!(!entry.open(&mut review).unwrap().enabled);
        assert!(grant.cancellation().is_cancelled());
        library.clear();
        assert!(!library.has_aliases());
    }

    #[test]
    fn actions_never_follow_a_copy_or_substitution() {
        let mut library = Library { report: Some(cards()), cursor: Some(0), ..Library::default() };
        let host = Host::Studio;
        library.save_alias("Score", host, &[]).unwrap();
        let entries = &mut library.report.as_mut().unwrap().catalog.entries;
        let mut copy = entries[0].clone();
        copy.path = "copy.craftplugin".into();
        entries.push(copy);
        let original = entries.remove(0);
        assert!(library.resolve_alias("score", host, &[]).is_err());
        let entries = &mut library.report.as_mut().unwrap().catalog.entries;
        entries[0].path = original.path.clone();
        entries[0].descriptor = original.descriptor.clone();
        entries[0].descriptor.status.digest.push('0');
        assert!(library.resolve_alias("score", host, &[]).is_err());
        let entry = &mut library.report.as_mut().unwrap().catalog.entries[0];
        *entry = original;
        entry.conflict = true;
        assert!(library.resolve_alias("score", host, &[]).is_err());
        library.remove_alias("score");
        assert!(library.save_alias("Score", host, &[]).is_err());
        library.report = Some(cards());
        library.save_alias("Score", host, &[]).unwrap();
        assert!(library.resolve_alias("score", host, &[]).is_ok());
    }

    #[test]
    fn illustrations_are_bounded_and_follow_the_scanned_card() {
        let library = Library { report: Some(cards()), ..Library::default() };
        for (i, entry) in library.report().unwrap().entries.iter().enumerate() {
            let mut review = Review::default();
            assert!(!entry.open(&mut review).unwrap().enabled);
            let card = review.card_offer().unwrap().card;
            let Some(Illustration::Card { headline, badge }) = library.illustration(i) else { panic!("missing card defaults") };
            assert!(card.headline.default.starts_with(headline.as_str()));
            assert_eq!(badge.is_some(), card.badge.default);
        }
        let mut card = Card::guest();
        card.headline.default = "x".repeat(120);
        card.badge.default = false;
        let mut review = Review::default();
        review.import(&card.pack().unwrap()).unwrap();
        let mut sample = Illustration::None;
        let descriptor = review.describe(&mut sample).unwrap();
        let Illustration::Card { headline, badge } = sample else { panic!("missing card sample") };
        assert!(headline.len() < card.headline.default.len());
        assert!(badge.is_none());
        assert!(!descriptor.status.enabled);
    }

    #[test]
    fn wipe_sample_uses_declared_geometry_without_a_grant() {
        let tool = crate::tool::Tool {
            schema: crate::tool::SCHEMA_ID.into(),
            id: "studio.example.sweep".into(),
            version: [1, 0, 0],
            title: "Sweep".into(),
            command: crate::tool::Command::Wipe(craft_field::frames::Wipe { slant: -0.25, reverse: true, softness: 0.4 }),
        };
        let mut review = Review::default();
        review.import(&tool.pack().unwrap()).unwrap();
        let mut sample = Illustration::None;
        let descriptor = review.describe(&mut sample).unwrap();
        let Illustration::Wipe { slant, reverse, softness } = sample else { panic!("missing edge") };
        assert!(reverse && slant < 0. && softness > 0.);
        assert!(!descriptor.status.enabled);
    }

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
        let mut entry = Entry {
            suite: None,
            descriptor,
            path: Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/cards/LeagueScore.craftplugin"),
            conflict: false,
        };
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
