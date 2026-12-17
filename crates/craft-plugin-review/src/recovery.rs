//! Compare a native editing hint with a completed library scan. No file access or activation.
use crate::library::{Catalog, Entry, Host};
use craft_ext_core::id::ExtensionId;

/// Identity of the saved member, independent of its location or containing suite.
#[derive(Clone, Copy, Debug)]
pub struct Saved<'a> {
    pub id: &'a str,
    /// Absent only if the record genuinely omitted the version.
    pub version: Option<[u32; 3]>,
    pub digest: &'a str,
    /// Native record format, independent of the package format.
    pub schema: u8,
}

#[derive(Debug)]
#[must_use]
pub enum Recovery<'a> {
    /// Unique matching snapshot entry. Check the operation and route, then explicitly
    /// recheck with Entry::read or Entry::open before starting a new review.
    Current(&'a Entry),
    /// No accepted entry has this ID.
    Missing,
    /// The ID exists, but the saved version or digest differs.
    Changed,
    /// Multiple exact sources or a catalog conflict affecting the candidate.
    Conflict,
    /// Invalid hint, unsupported schema, oversized snapshot or unavailable host target.
    Unsupported,
    /// The saved schema exceeds the editor's supported schema.
    NewerState,
    /// No usable editing hint, including a host-detected manual change.
    NativeOnly,
}

/// Use the full result of Catalog::scan, before UI filtering. Pass None if native
/// edits invalidated the hint. Only an exact schema match is supported here.
pub fn resolve<'a>(saved: Option<Saved<'_>>, supported_schema: u8, host: Host, catalog: &'a Catalog) -> Recovery<'a> {
    let Some(saved) = saved else {
        return Recovery::NativeOnly;
    };
    if saved.schema > supported_schema {
        return Recovery::NewerState;
    }
    if saved.schema != supported_schema
        || catalog.entries.len() > 1024 // Catalog::scan refuses larger snapshots.
        || ExtensionId::new(saved.id).is_err()
        || saved.digest.len() != 64
        || !saved.digest.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Recovery::Unsupported;
    }

    let mut known = false;
    let mut exact = None;
    for entry in &catalog.entries {
        let status = &entry.descriptor.status;
        if status.id != saved.id {
            continue;
        }
        known = true;
        if saved.version.is_some_and(|v| v != status.version) {
            continue;
        }
        // Without a saved version, only the digest can identify the relevant release.
        let matches_digest = status.digest == saved.digest;
        if entry.conflict && (saved.version.is_some() || matches_digest) {
            return Recovery::Conflict;
        }
        if matches_digest && exact.replace(entry).is_some() {
            return Recovery::Conflict;
        }
    }
    match exact {
        Some(entry) if entry.target(host).is_ok() => Recovery::Current(entry),
        Some(_) => Recovery::Unsupported,
        None if known => Recovery::Changed,
        None => Recovery::Missing,
    }
}

#[cfg(test)]
mod tests {
    use super::{Recovery::*, *};
    use crate::{library::Origin, suite::Suite};

    const CARD: &[u8] = include_bytes!("../../../examples/cards/GuestCard.craftplugin");
    const LIGHT: &[u8] = include_bytes!("../../../examples/tools/StudioRim.craftplugin");

    fn member() -> Entry {
        let bytes = Suite::build("studio.example.pair", "Pair", [2, 0, 0], &[CARD.to_vec(), LIGHT.to_vec()]).unwrap();
        let suite = Suite::read(&bytes).unwrap();
        let descriptor = suite.entries()[0].clone();
        Entry {
            descriptor,
            suite: Some(Origin { id: suite.id, version: suite.version, digest: suite.digest }),
            path: Default::default(), // A snapshot match must not depend on a readable file.
            conflict: false,
        }
    }

    fn hint(entry: &Entry) -> Saved<'_> {
        let s = &entry.descriptor.status;
        Saved { id: &s.id, version: Some(s.version), digest: &s.digest, schema: 1 }
    }

    fn check<'a>(saved: Saved<'_>, catalog: &'a Catalog) -> Recovery<'a> {
        resolve(Some(saved), 1, Host::EffectCraft, catalog)
    }

    #[test]
    fn suite_member_matches_without_opening_the_container() {
        let mut catalog = Catalog::default();
        catalog.entries.push(member());
        let entry = &catalog.entries[0];
        let saved = hint(entry);
        let Current(found) = check(saved, &catalog) else { panic!("expected member") };
        assert!(std::ptr::eq(found, entry));
        assert!(!found.descriptor.status.enabled);
        assert!(found.read().is_err());
        let suite = entry.suite.as_ref().unwrap();
        assert!(matches!(check(Saved { digest: &suite.digest, ..saved }, &catalog), Changed));
        assert!(matches!(check(Saved { id: &suite.id, ..saved }, &catalog), Missing));
        assert!(matches!(check(Saved { version: None, ..saved }, &catalog), Current(_)));
        assert!(matches!(check(Saved { version: None, digest: &suite.digest, ..saved }, &catalog), Changed));
        assert!(matches!(check(Saved { version: Some(suite.version), ..saved }, &catalog), Changed));
    }

    #[test]
    fn conflicts_and_host_refusals_never_return_an_entry() {
        let original = member();
        let saved = hint(&original);
        let mut catalog = Catalog::default();
        assert!(matches!(check(saved, &catalog), Missing));
        catalog.entries.push(original.clone());
        assert!(matches!(resolve(Some(saved), 1, Host::Studio, &catalog), Unsupported));
        catalog.entries[0].descriptor.targets.iter_mut().find(|t| t.host == Host::EffectCraft).unwrap().refusal = Some("Unavailable".into());
        assert!(matches!(check(saved, &catalog), Unsupported));
        catalog.entries[0].conflict = true;
        assert!(matches!(check(saved, &catalog), Conflict));
        catalog.entries[0] = original.clone();
        let mut standalone = original.clone();
        standalone.suite = None;
        catalog.entries.push(standalone);
        assert!(matches!(check(saved, &catalog), Conflict));
        catalog.entries[1].descriptor.status.version = [3, 0, 0];
        catalog.entries[1].descriptor.status.digest = "0".repeat(64);
        catalog.entries[1].conflict = true;
        assert!(matches!(check(saved, &catalog), Current(_)));
        catalog.entries.reverse();
        assert!(matches!(check(Saved { version: None, ..saved }, &catalog), Current(_)));
    }

    #[test]
    fn native_and_schema_decisions_precede_lookup() {
        let catalog = Catalog::default();
        let original = member();
        let saved = hint(&original);
        assert!(matches!(resolve(None, 1, Host::PhotoCraft, &catalog), NativeOnly));
        assert!(matches!(check(Saved { schema: 2, ..saved }, &catalog), NewerState));
        assert!(matches!(resolve(Some(saved), 2, Host::FilmCraft, &catalog), Unsupported));
        assert!(matches!(check(Saved { id: "bad id", ..saved }, &catalog), Unsupported));
        assert!(matches!(check(Saved { digest: "", ..saved }, &catalog), Unsupported));
        assert!(matches!(check(Saved { digest: &"A".repeat(64), ..saved }, &catalog), Unsupported));
    }
}
