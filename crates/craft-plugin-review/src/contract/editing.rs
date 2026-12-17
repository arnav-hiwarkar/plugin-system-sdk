//! A saved project reader is independent of the command used to create an object.
use super::{Command, Descriptor, Host, Profile};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy)]
pub(super) struct Record {
    pub key: &'static str,
    pub host: Host,
    pub version: u8,
}

macro_rules! records {
    ($($pattern:pat => ($key:literal, $host:ident, $version:literal)),+ $(,)?) => {
        pub(super) const RECORDS: &[Record] = &[$(Record { key: $key, host: Host::$host, version: $version }),+];

        pub(super) fn record(command: &Command) -> Option<Record> {
            match command {
                $($pattern => Some(Record { key: $key, host: Host::$host, version: $version }),)+
                _ => None,
            }
        }
    }
}

records! {
    Command::Surface(craft_field::surfaces::Surface::Lathe { .. }) => ("state.lathe", EffectCraft, 2),
    Command::Surface(_) => ("state.surface", EffectCraft, 1),
    Command::Pattern(_) => ("state.pattern", PhotoCraft, 1),
    Command::Wipe(_) => ("state.wipe", FilmCraft, 2),
    Command::Audio(_) => ("state.audio", FilmCraft, 1),
    Command::Spectrum(_) => ("state.spectrum", FilmCraft, 1),
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EditingDecision {
    Supported,
    Unreported,
    Incompatible,
    PackageRefused,
}

/// Whether a recipient with this profile can re-edit an instance written by
/// the current SDK. This never authorizes a migration or a package update.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct EditingReport {
    pub key: &'static str,
    pub schema: u8,
    pub reader: Option<u16>,
    pub decision: EditingDecision,
}

impl EditingReport {
    pub fn summary(&self) -> String {
        let record = format!("{} v{}", self.key, self.schema);
        match self.decision {
            EditingDecision::Supported => format!("{record} · reader available. Recheck the original package and output before editing."),
            EditingDecision::Unreported => {
                format!("{record} · no record reader listed. Verify with a matching editor before sharing for re-editing.")
            }
            EditingDecision::Incompatible => format!(
                "{record} · profile reader v{} cannot confirm this record. Keep the native result and use a matching editor for changes.",
                self.reader.unwrap_or(0)
            ),
            EditingDecision::PackageRefused => format!("{record} · package unavailable for re-editing in this profile."),
        }
    }
}

impl Descriptor {
    /// Check the editing record against this SDK's built-in editor profile.
    pub fn editing(&self, host: Host, limits: &BTreeMap<String, u16>) -> Option<EditingReport> {
        self.editing_with(Profile::builtin(host), limits)
    }

    /// Only reports an editor's own optional package-specific record. A missing
    /// record says nothing about ordinary native layer, clip or project editing.
    pub fn editing_with(&self, profile: &Profile, limits: &BTreeMap<String, u16>) -> Option<EditingReport> {
        let record = self.contract.record?;
        if profile.host != record.host {
            return None;
        }
        // Record schemas require an exact match. Capping an unknown newer
        // schema must never turn it into a known compatible reader.
        let reader = profile
            .capabilities
            .get(record.key)
            .map(|&v| if v == u16::from(record.version) { v.min(limits.get(record.key).copied().unwrap_or(v)) } else { v });
        let decision = if self.compatibility_with(profile, limits).is_err() {
            EditingDecision::PackageRefused
        } else {
            match reader {
                None => EditingDecision::Unreported,
                Some(v) if v == u16::from(record.version) => EditingDecision::Supported,
                Some(_) => EditingDecision::Incompatible,
            }
        };
        Some(EditingReport { key: record.key, schema: record.version, reader, decision })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Review;

    #[test]
    fn a_working_package_can_have_an_unreadable_edit_record() {
        let mut review = Review::default();
        review.import(include_bytes!("../../../../examples/tools/WindowSweep.craftplugin")).unwrap();
        let descriptor = review.descriptor().unwrap();
        let mut profile = Profile::current(Host::FilmCraft);
        let limits = BTreeMap::new();
        let check = |p: &Profile| descriptor.editing_with(p, &limits).unwrap().decision;
        assert_eq!(check(&profile), EditingDecision::Supported);
        assert_eq!(descriptor.contract.required()["tool.wipe"], 1);
        for level in [0, 1, 3, u16::MAX] {
            profile.capabilities.insert("state.wipe".into(), level);
            assert_eq!(check(&profile), EditingDecision::Incompatible);
            let capped = descriptor.editing_with(&profile, &BTreeMap::from([("state.wipe".into(), 2)])).unwrap();
            assert_eq!(capped.decision, EditingDecision::Incompatible);
            assert_eq!(capped.reader, Some(level));
            assert!(descriptor.compatibility_with(&profile, &limits).unwrap().is_empty());
        }
        profile.capabilities.remove("state.wipe");
        let legacy = Profile::read(&serde_json::to_vec(&profile).unwrap()).unwrap();
        assert_eq!(check(&legacy), EditingDecision::Unreported);
        assert_eq!(descriptor.editing_with(&legacy, &BTreeMap::from([("state.wipe".into(), 2)])).unwrap().reader, None);
        profile.capabilities.insert("state.wipe".into(), 2);
        profile.capabilities.remove("tool.wipe");
        assert_eq!(check(&profile), EditingDecision::PackageRefused);
        assert!(descriptor.editing_with(&Profile::current(Host::EffectCraft), &limits).is_none());
        assert!(!review.status().unwrap().enabled);
    }

    #[test]
    fn editor_profiles_advertise_only_their_registered_record_types() {
        for host in [Host::PhotoCraft, Host::EffectCraft, Host::FilmCraft] {
            let profile = Profile::current(host);
            for record in RECORDS {
                assert_eq!(profile.capabilities.get(record.key).copied(), (host == record.host).then_some(u16::from(record.version)));
            }
        }
    }
}
