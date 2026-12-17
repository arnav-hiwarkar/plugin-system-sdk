//! A collection is a distribution unit. Each member still starts its own review.
use crate::{Review, card::validate_identity, carrier, glow::MAX_DECLARATION, library::Descriptor, package_digest, read_package};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, path::Path};

pub const SCHEMA_ID: &str = "craft.suite.1";
const COUNT: &str = "Choose 2 to 16 distinct native packages.";
const SIZE: &str = "The combined suite declaration exceeds 64 KiB. Split it into smaller suites.";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: String,
    id: String,
    title: String,
    version: [u32; 3],
    entries: Vec<String>,
}

#[derive(Debug)]
pub struct Suite {
    pub id: String,
    pub title: String,
    pub version: [u32; 3],
    pub digest: String,
    entries: Vec<Descriptor>,
    packages: Vec<Vec<u8>>,
}
pub(crate) fn is_suite(bytes: &[u8]) -> bool {
    carrier::read(bytes, MAX_DECLARATION).is_some_and(|data| data.starts_with(br#"{"schema":"craft.suite."#))
}

impl Suite {
    pub fn build(id: &str, title: &str, version: [u32; 3], members: &[Vec<u8>]) -> Result<Vec<u8>, String> {
        validate_identity(id, title)?;
        if !(2..=16).contains(&members.len()) {
            return Err(COUNT.into());
        }
        let mut remaining = MAX_DECLARATION;
        let mut entries = Vec::with_capacity(members.len());
        for bytes in members {
            let data = carrier::read(bytes, MAX_DECLARATION).ok_or("Choose a valid single-entry .craftplugin file.")?;
            remaining = remaining.checked_sub(data.len()).ok_or(SIZE)?;
            entries.push(std::str::from_utf8(data).map_err(|_| "Only text declarations can join a suite.")?.to_owned());
        }
        let data = serde_json::to_vec(&Manifest { schema: SCHEMA_ID.into(), id: id.into(), title: title.into(), version, entries })
            .map_err(|e| e.to_string())?;
        if data.len() > MAX_DECLARATION {
            return Err(SIZE.into());
        }
        let bytes = carrier::wrap(&data);
        Self::read(&bytes)?;
        Ok(bytes)
    }
    pub fn open(path: &Path) -> Result<Self, String> {
        Self::read(&read_package(path)?)
    }
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        Self::inspect(bytes, |_| {})
    }
    pub(crate) fn inspect(bytes: &[u8], mut sample: impl FnMut(crate::library::Illustration)) -> Result<Self, String> {
        let data = carrier::read(bytes, MAX_DECLARATION).ok_or("Choose a valid suite up to 64 KiB.")?;
        let manifest: Manifest = serde_json::from_slice(data).map_err(|_| "Open a multi-entry suite built by Studio or craft-ext.")?;
        if manifest.schema != SCHEMA_ID {
            return Err("Unsupported suite schema. Check for a compatible editor.".into());
        }
        validate_identity(&manifest.id, &manifest.title)?;
        if !(2..=16).contains(&manifest.entries.len()) {
            return Err(COUNT.into());
        }
        if serde_json::to_vec(&manifest).map_err(|e| e.to_string())? != data {
            return Err("Repack this suite to produce canonical bytes.".into());
        }
        let mut ids = BTreeSet::from([manifest.id.clone()]);
        let mut entries = Vec::new();
        let mut packages = Vec::new();
        let mut review = Review::default();
        for entry in manifest.entries {
            let member = carrier::wrap(entry.as_bytes());
            let status = review.import(&member).map_err(|e| format!("Entry {}: {e}", entries.len() + 1))?;
            if !ids.insert(status.id.clone()) {
                return Err(format!("Use a distinct ID for each entry and the suite. Duplicate: {}", status.id));
            }
            let mut illustration = crate::library::Illustration::None;
            let mut descriptor = review.describe(&mut illustration)?;
            descriptor.contract.in_suite();
            sample(illustration);
            entries.push(descriptor);
            packages.push(member);
        }
        Ok(Self { id: manifest.id, title: manifest.title, version: manifest.version, digest: package_digest(bytes), entries, packages })
    }
    pub(crate) fn into_entries(self) -> Vec<Descriptor> {
        self.entries
    }
    pub fn entries(&self) -> &[Descriptor] {
        &self.entries
    }
    pub fn member(&self, id: &str) -> Result<&[u8], String> {
        let index = self.entries.iter().position(|d| d.status.id == id).ok_or("That suite entry is missing. Refresh the library.")?;
        Ok(&self.packages[index])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const CARD: &[u8] = include_bytes!("../../../examples/cards/GuestCard.craftplugin");
    const LIGHT: &[u8] = include_bytes!("../../../examples/tools/StudioRim.craftplugin");
    fn build(members: &[Vec<u8>]) -> Result<Vec<u8>, String> {
        Suite::build("org.example.production", "Production", [1, 0, 0], members)
    }
    #[test]
    fn distinct_members_are_reviewed_separately() {
        let bytes = build(&[CARD.to_vec(), LIGHT.to_vec()]).unwrap();
        let suite = Suite::read(&bytes).unwrap();
        assert!(suite.entries().iter().all(|d| !d.status.enabled));
        let mut review = Review::default();
        assert!(review.import(&bytes).is_err());
        review.import(suite.member("studio.example.guest-card").unwrap()).unwrap();
        let offer = review.card_offer().unwrap();
        review.import(suite.member("studio.example.studio-rim").unwrap()).unwrap();
        assert!(review.card_offer().is_err());
        assert_ne!(offer.status.digest, suite.digest);
        assert!(suite.member("org.example.production").is_err());
    }
    #[test]
    fn reject_duplicates_nesting_bad_framing_and_amplification() {
        assert!(build(&[CARD.to_vec(), CARD.to_vec()]).is_err());
        let suite = build(&[CARD.to_vec(), LIGHT.to_vec()]).unwrap();
        assert!(build(&[suite, CARD.to_vec()]).is_err());
        assert!(build(&[LIGHT.to_vec(), vec![1; 32]]).is_err());
        assert!(build(&vec![CARD.to_vec(); 17]).is_err());
        assert!(build(&[carrier::wrap(&vec![b' '; MAX_DECLARATION]), CARD.to_vec()]).is_err());
    }
}
