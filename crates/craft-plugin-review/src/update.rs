//! Compare two validated packages without enabling either one.
use crate::{
    Review,
    glow::MAX_PACKAGE_BYTES,
    library::{Descriptor, Host},
    read_package,
    suite::{self, Suite},
};
use serde::Serialize;
use std::{collections::BTreeMap, path::Path};

#[derive(Debug, Serialize)]
pub struct Package {
    pub id: String,
    pub version: [u32; 3],
    pub digest: String,
    pub schema: &'static str,
}

impl Package {
    fn single(d: &Descriptor) -> Self {
        let s = &d.status;
        Self { id: s.id.clone(), version: s.version, digest: s.digest.clone(), schema: s.schema }
    }

    fn label(&self) -> String {
        let [a, b, c] = self.version;
        format!("{} {a}.{b}.{c} · {} · {}", self.id, self.schema, self.digest)
    }
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Change {
    Added,
    Removed,
    Changed,
    Unchanged,
}

#[derive(Debug, Serialize)]
pub struct Regression {
    pub host: Host,
    pub reason: String,
}

#[derive(Debug, Serialize)]
pub struct Entry {
    pub change: Change,
    pub prior: Option<Descriptor>,
    pub candidate: Option<Descriptor>,
    pub permission_changed: bool,
    /// Includes higher minimum levels and formerly optional capabilities.
    pub new_required: BTreeMap<&'static str, u16>,
    pub reader_changed: bool,
    pub recipe_api_changed: bool,
    pub saved_schema_changed: bool,
    pub regressions: Vec<Regression>,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub schema: &'static str,
    pub advisory: &'static str,
    pub prior: Package,
    pub candidate: Package,
    pub identity_changed: bool,
    pub entries: Vec<Entry>,
}

fn inspect(bytes: &[u8]) -> Result<(Package, Vec<Descriptor>), String> {
    if bytes.len() > MAX_PACKAGE_BYTES {
        return Err(format!("Choose a package up to {MAX_PACKAGE_BYTES} bytes."));
    }
    if suite::is_suite(bytes) {
        let suite = Suite::read(bytes)?;
        let package = Package { id: suite.id.clone(), version: suite.version, digest: suite.digest.clone(), schema: suite::SCHEMA_ID };
        return Ok((package, suite.into_entries()));
    }
    let mut review = Review::default();
    review.import(bytes)?;
    let d = review.descriptor()?;
    Ok((Package::single(&d), vec![d]))
}

fn entry(prior: Option<Descriptor>, candidate: Option<Descriptor>) -> Entry {
    let a = prior.as_ref();
    let b = candidate.as_ref();
    let change = match (a, b) {
        (None, _) => Change::Added,
        (_, None) => Change::Removed,
        (Some(x), Some(y)) if x.status.digest == y.status.digest && x.contract.required() == y.contract.required() => Change::Unchanged,
        _ => Change::Changed,
    };
    let mut new_required = BTreeMap::new();
    if let Some(next) = b {
        for (&name, &level) in next.contract.required() {
            if a.and_then(|d| d.contract.required().get(name)).is_none_or(|&v| v < level) {
                new_required.insert(name, level);
            }
        }
    }
    let mut regressions = Vec::new();
    let limits = BTreeMap::new();
    if let Some(old) = a {
        for host in [Host::EffectCraft, Host::FilmCraft, Host::PhotoCraft] {
            let Ok(previous) = old.compatibility(host, &limits) else { continue };
            match b.map(|d| d.compatibility(host, &limits)) {
                None => regressions.push(Regression { host, reason: "Entry removed.".into() }),
                Some(Err(reason)) => regressions.push(Regression { host, reason }),
                Some(Ok(notices)) => {
                    for notice in notices {
                        if !previous.contains(&notice) {
                            regressions.push(Regression { host, reason: format!("New fallback · {notice}") });
                        }
                    }
                }
            }
        }
    }
    Entry {
        change,
        permission_changed: a.map(|d| &d.permission) != b.map(|d| &d.permission),
        reader_changed: a.map(|d| d.status.schema) != b.map(|d| d.status.schema),
        recipe_api_changed: a.and_then(|d| d.contract.recipe_api) != b.and_then(|d| d.contract.recipe_api),
        saved_schema_changed: a.and_then(|d| d.contract.saved_schema) != b.and_then(|d| d.contract.saved_schema),
        prior,
        candidate,
        new_required,
        regressions,
    }
}

/// Compare caller-supplied bytes. A single pair is compared directly even if its IDs differ.
/// Suite members are matched by ID, including when one side becomes a suite.
pub fn compare(prior: &[u8], candidate: &[u8]) -> Result<Report, String> {
    let (prior, mut old) = inspect(prior).map_err(|e| format!("Prior package: {e}"))?;
    let (candidate, mut next) = inspect(candidate).map_err(|e| format!("Candidate package: {e}"))?;
    let entries = if old.len() == 1 && next.len() == 1 {
        vec![entry(old.pop(), next.pop())]
    } else {
        let mut entries = Vec::new();
        for d in old {
            let matched = next.iter().position(|n| n.status.id == d.status.id).map(|i| next.remove(i));
            entries.push(entry(Some(d), matched));
        }
        entries.extend(next.into_iter().map(|d| entry(None, Some(d))));
        entries
    };
    Ok(Report {
        schema: "craft.update.1",
        advisory: "Advisory only · no trust decision, installation or grants. Review each entry before enabling.",
        identity_changed: prior.id != candidate.id,
        prior,
        candidate,
        entries,
    })
}

/// Compare two picker-selected regular files using the SDK's bounded reader.
pub fn compare_files(prior: &Path, candidate: &Path) -> Result<Report, String> {
    let a = read_package(prior).map_err(|e| format!("Prior package {}: {e}", prior.display()))?;
    let b = read_package(candidate).map_err(|e| format!("Candidate package {}: {e}", candidate.display()))?;
    compare(&a, &b)
}

impl Report {
    /// Plain text diagnostics shared by authoring surfaces.
    pub fn lines(&self) -> Vec<String> {
        let mut lines = vec![self.advisory.into(), format!("Prior · {}", self.prior.label()), format!("Candidate · {}", self.candidate.label())];
        if self.identity_changed {
            lines.push("Different package IDs · verify the intended replacement.".into());
        }
        for e in &self.entries {
            let a = e.prior.as_ref();
            let b = e.candidate.as_ref();
            lines.push(format!("{:?} entry", e.change));
            for (side, d) in [("Prior", a), ("Candidate", b)] {
                if let Some(d) = d {
                    lines.push(format!("  {side} · {} · {}", Package::single(d).label(), d.operation));
                }
            }
            if e.permission_changed {
                let permission = |d: Option<&Descriptor>| d.map_or("none", |d| d.permission.as_str()).to_owned();
                lines.push(format!("  Requested access · {} → {}", permission(a), permission(b)));
            }
            for (name, level) in &e.new_required {
                lines.push(format!("  New requirement · {name} v{level}"));
            }
            if e.reader_changed {
                lines.push(format!("  Reader schema · {} → {}", a.map_or("none", |d| d.status.schema), b.map_or("none", |d| d.status.schema)));
            }
            if e.recipe_api_changed {
                let api = |d: Option<&Descriptor>| d.and_then(|d| d.contract.recipe_api).map_or_else(|| "none".into(), |[x, y]| format!("{x}.{y}"));
                lines.push(format!("  Recipe API · {} → {}", api(a), api(b)));
            }
            if e.saved_schema_changed {
                let saved =
                    |d: Option<&Descriptor>| d.and_then(|d| d.contract.saved_schema).map_or_else(|| "none".into(), |(h, v)| format!("{h:?} v{v}"));
                lines.push(format!("  Saved data schema · {} → {}", saved(a), saved(b)));
            }
            for loss in &e.regressions {
                lines.push(format!("  Reduced support · {:?} · {}", loss.host, loss.reason));
            }
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tool::Tool;
    const CARD: &[u8] = include_bytes!("../../../examples/cards/GuestCard.craftplugin");
    const AUDIO: &[u8] = include_bytes!("../../../examples/tools/VoiceLift.craftplugin");

    #[test]
    fn worked_updates_keep_the_instance_schema_and_host_requirements() {
        macro_rules! check_pair {
            ($name:literal) => {{
                let old = include_bytes!(concat!("../../../examples/tools/", $name, ".craftplugin"));
                let source = include_bytes!(concat!("../../../examples/updates/", $name, ".json"));
                let new = include_bytes!(concat!("../../../examples/updates/", $name, ".craftplugin"));
                assert_eq!(Tool::read(source).unwrap().pack().unwrap().as_slice(), new.as_slice());
                let report = compare(old, new).unwrap();
                assert!(!report.identity_changed);
                assert!(report.candidate.version > report.prior.version);
                let item = &report.entries[0];
                assert_eq!(item.change, Change::Changed);
                assert!(item.new_required.is_empty() && item.regressions.is_empty());
                assert!(!item.permission_changed && !item.saved_schema_changed);
            }};
        }
        check_pair!("SilkHelix");
        check_pair!("WindowSweep");
        check_pair!("MintIslands");
    }

    #[test]
    fn same_id_and_version_can_change_access_and_saved_editor() {
        let mut tool = Tool::read(include_bytes!("../../../examples/tools/MintIslands.json")).unwrap();
        tool.id = "studio.example.voice-lift".into();
        let bytes = tool.pack().unwrap();
        let report = compare(AUDIO, &bytes).unwrap();
        assert!(!report.identity_changed);
        assert_eq!(report.prior.version, report.candidate.version);
        assert_ne!(report.prior.digest, report.candidate.digest);
        let [e] = report.entries.as_slice() else { panic!() };
        assert_eq!(e.change, Change::Changed);
        assert!(e.permission_changed && e.saved_schema_changed && !e.reader_changed);
        assert!(e.new_required.contains_key("tool.pattern"));
        assert_eq!(e.regressions.iter().map(|r| r.host).collect::<Vec<_>>(), [Host::FilmCraft]);
        let reverse = compare(&bytes, AUDIO).unwrap();
        assert_eq!(reverse.entries[0].regressions[0].host, Host::PhotoCraft);
        assert!(reverse.entries[0].new_required.contains_key("tool.audio"));
    }

    #[test]
    fn wrapping_an_unchanged_entry_adds_a_reader_requirement() {
        let suite = Suite::build("org.example.sound", "Sound", [1, 0, 0], &[CARD.to_vec(), AUDIO.to_vec()]).unwrap();
        let report = compare(AUDIO, &suite).unwrap();
        let e = &report.entries[0];
        assert!(report.identity_changed);
        assert_eq!(e.change, Change::Changed);
        assert_eq!(e.new_required, BTreeMap::from([("package.suite", 1)]));
        assert!(!e.permission_changed);
        let pair = compare(CARD, AUDIO).unwrap();
        assert!(pair.identity_changed && pair.entries[0].reader_changed);
        assert!(pair.entries[0].saved_schema_changed);
    }

    #[test]
    fn errors_identify_the_invalid_side() {
        let oversized = vec![0; MAX_PACKAGE_BYTES + 1];
        assert!(compare(&oversized, CARD).unwrap_err().contains("Prior"));
        assert!(compare(AUDIO, &oversized).unwrap_err().contains("Candidate"));
        assert!(compare(CARD, &AUDIO[1..]).unwrap_err().contains("Candidate"));
    }
}
