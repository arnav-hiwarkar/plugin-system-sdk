//! Offline simulation of a particular editor's reader and capabilities.
//! Profiles are descriptive input only and can never widen the built-in handler set.
use super::{Contract, Host, TOOLS};
use crate::adapter::{self, Surface};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::LazyLock};

const SCHEMA: &str = "craft.host-profile.1";
pub const MAX_PROFILE_BYTES: usize = 32 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    schema: String,
    pub host: Host,
    pub readers: Vec<String>,
    pub recipe_api: [u16; 2],
    #[serde(deserialize_with = "unique_capabilities")]
    pub capabilities: BTreeMap<String, u16>,
}

fn unique_capabilities<'de, D: serde::Deserializer<'de>>(d: D) -> Result<BTreeMap<String, u16>, D::Error> {
    struct Unique;
    impl<'de> serde::de::Visitor<'de> for Unique {
        type Value = BTreeMap<String, u16>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("unique capability keys")
        }
        fn visit_map<M: serde::de::MapAccess<'de>>(self, mut entries: M) -> Result<Self::Value, M::Error> {
            let mut map = BTreeMap::new();
            while let Some((key, version)) = entries.next_entry::<String, u16>()? {
                if map.len() >= 256 || !valid_key(&key) || map.insert(key, version).is_some() {
                    return Err(serde::de::Error::custom("Use at most 256 distinct, valid capability names."));
                }
            }
            Ok(map)
        }
    }
    d.deserialize_map(Unique)
}

fn valid_key(s: &str) -> bool {
    s.len() <= 96
        && s.split('.').all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-')))
}

impl Profile {
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_PROFILE_BYTES {
            return Err(format!("The profile exceeds {MAX_PROFILE_BYTES} bytes."));
        }
        let p: Self = serde_json::from_slice(bytes).map_err(|e| format!("Select JSON exported by craft-ext capabilities. {e}"))?;
        if p.schema != SCHEMA || p.host == Host::Studio || p.readers.len() > 32 || !p.readers.iter().all(|s| valid_key(s)) {
            return Err("Use a craft.host-profile.1 editor snapshot from craft-ext capabilities.".into());
        }
        Ok(p)
    }

    pub fn current(host: Host) -> Self {
        Self::builtin(host).clone()
    }
    pub(super) fn level(&self, key: &str) -> u16 {
        self.capabilities.get(key).copied().unwrap_or(0)
    }
    pub(super) fn builtin(host: Host) -> &'static Self {
        static EC: LazyLock<Profile> = LazyLock::new(|| Profile::build(Host::EffectCraft));
        static FC: LazyLock<Profile> = LazyLock::new(|| Profile::build(Host::FilmCraft));
        static PC: LazyLock<Profile> = LazyLock::new(|| Profile::build(Host::PhotoCraft));
        static STUDIO: LazyLock<Profile> = LazyLock::new(|| Profile::build(Host::Studio));
        match host {
            Host::EffectCraft => &EC,
            Host::FilmCraft => &FC,
            Host::PhotoCraft => &PC,
            Host::Studio => &STUDIO,
        }
    }

    fn build(host: Host) -> Self {
        let mut profile = Self { schema: SCHEMA.into(), host, recipe_api: crate::recipe::API, readers: vec![], capabilities: BTreeMap::new() };
        if host == Host::Studio {
            profile.readers.push(crate::glow::SCHEMA_ID.into());
            profile.capabilities.insert("inspect.receipt".into(), 1);
            return profile;
        }
        profile.readers =
            [crate::reference::SCHEMA_ID, crate::recipe::SCHEMA_ID, crate::tool::SCHEMA_ID, crate::card::SCHEMA_ID].map(str::to_owned).to_vec();
        let available = &mut profile.capabilities;
        available.insert("package.suite".into(), 1);
        available.insert("ui.card".into(), 1);
        for reg in TOOLS.iter().filter(|reg| reg.hosts.contains(&host)) {
            available.insert(reg.name.into(), 1);
        }
        for record in super::editing::RECORDS.iter().filter(|r| r.host == host) {
            available.insert(record.key.into(), u16::from(record.version));
        }
        if host == Host::PhotoCraft {
            available.insert("tool.curve_stack".into(), 2);
        }
        if host == Host::EffectCraft {
            available.insert("scene.lathe".into(), 1);
        }
        if host == Host::FilmCraft {
            available.insert("timeline.markers".into(), 1);
        }
        for adapter in adapter::CURRENT {
            let editor = match adapter.surface() {
                Surface::Layer => Host::EffectCraft,
                Surface::Clip | Surface::DialoguePicker => Host::FilmCraft,
                Surface::Selection => Host::PhotoCraft,
            };
            if editor != host {
                continue;
            }
            for &operation in adapter.operations() {
                let projection = Contract::recipe(operation, adapter.capabilities(), None);
                for (key, level) in projection.required.into_iter().chain(projection.optional) {
                    let existing = available.entry(key.into()).or_default();
                    *existing = (*existing).max(level);
                }
            }
        }
        profile
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Review, library::Descriptor, suite::Suite};

    fn describe(bytes: &[u8]) -> Descriptor {
        let mut review = Review::default();
        review.import(bytes).unwrap();
        review.descriptor().unwrap()
    }

    #[test]
    fn profile_round_trip_and_reader_refusal() {
        let mut p = Profile::current(Host::PhotoCraft);
        let d = describe(include_bytes!("../../../../examples/recipes/Aureole.craftplugin"));
        let bytes = serde_json::to_vec(&p).unwrap();
        let restored = Profile::read(&bytes).unwrap();
        assert!(d.compatibility_with(&restored, &BTreeMap::new()).is_ok());
        p.recipe_api = [0, 99];
        assert!(d.compatibility_with(&p, &BTreeMap::new()).unwrap_err().contains("recipe API"));
        p.recipe_api = restored.recipe_api;
        p.readers.clear();
        assert!(d.compatibility_with(&p, &BTreeMap::new()).unwrap_err().contains("cannot read"));
    }

    #[test]
    fn suites_need_a_reader_but_standalone_members_do_not() {
        let suite = Suite::read(include_bytes!("../../../../examples/suites/FirstLight.craftplugin")).unwrap();
        let mut p = Profile::current(Host::FilmCraft);
        p.capabilities.remove("package.suite");
        for entry in suite.entries() {
            assert!(entry.compatibility_with(&p, &BTreeMap::new()).unwrap_err().contains("package.suite"));
            let d = describe(suite.member(&entry.status.id).unwrap());
            assert!(d.compatibility_with(&p, &BTreeMap::new()).is_ok());
        }
    }

    #[test]
    fn profiles_cannot_add_unknown_requirements_or_forge_handlers() {
        let mut p = Profile::current(Host::FilmCraft);
        p.capabilities.insert("tool.future".into(), 10);
        let mut d = describe(include_bytes!("../../../../examples/tools/VoiceLift.craftplugin"));
        d.contract.required.insert("tool.future", 1);
        assert!(d.compatibility_with(&p, &BTreeMap::new()).unwrap_err().contains("tool.future"));
        let bad = serde_json::to_string(&p).unwrap().replace("\"tool.future\":10", "\"tool.future\":1,\"tool.future\":10");
        assert!(Profile::read(bad.as_bytes()).is_err());
        assert!(Profile::read(&vec![b' '; MAX_PROFILE_BYTES + 1]).is_err());
    }
}
