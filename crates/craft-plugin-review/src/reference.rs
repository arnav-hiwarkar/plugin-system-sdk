use crate::{SDK_PIN, carrier};
use serde::Deserialize;
use std::fmt;

pub const SCHEMA_ID: &str = "craft.reference.1";
const MAX_DECLARATION: usize = 192;
pub(crate) const VERSION: [u32; 3] = [1, 0, 0];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Reference {
    Beacon,
    Dialogue,
    Portrait,
    Mend,
    Formation,
    Pulse,
    Drift,
    Timing,
    Motion,
    Grade,
}

#[derive(Debug)]
pub struct Error(&'static str);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for Error {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile<'a> {
    schema: &'a str,
    sdk_pin: &'a str,
    operation: Reference,
    host: &'a str,
}

impl Reference {
    pub const ALL: &'static [Self] = &[
        Self::Grade,
        Self::Beacon,
        Self::Drift,
        Self::Timing,
        Self::Motion,
        Self::Formation,
        Self::Dialogue,
        Self::Pulse,
        Self::Portrait,
        Self::Mend,
    ];

    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        let data = carrier::read(bytes, MAX_DECLARATION).ok_or(Error("Invalid reference package framing."))?;
        Self::read_member(data)
    }

    pub(crate) fn read_member(data: &[u8]) -> Result<Self, Error> {
        if data.len() > MAX_DECLARATION {
            return Err(Error("Reference declaration is too large."));
        }
        let profile: Profile<'_> = serde_json::from_slice(data).map_err(|_| Error("Invalid reference declaration."))?;
        if profile.schema != SCHEMA_ID {
            return Err(Error("Unsupported reference schema."));
        }
        if profile.sdk_pin != SDK_PIN {
            return Err(Error("Invalid or unsupported reference SDK revision."));
        }
        if profile.host != profile.operation.host() {
            return Err(Error("Reference operation does not belong to the declared host."));
        }
        if data != profile.operation.declaration().as_bytes() {
            return Err(Error("Reference declaration must use canonical JSON."));
        }
        Ok(profile.operation)
    }

    pub fn bytes(self) -> Vec<u8> {
        carrier::wrap(self.declaration().as_bytes())
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Beacon => "Beacon",
            Self::Dialogue => "Dialogue",
            Self::Portrait => "Portrait",
            Self::Mend => "Mend",
            Self::Formation => "Formation",
            Self::Pulse => "Pulse",
            Self::Timing => "Timing",
            Self::Motion => "Motion",
            Self::Drift => "Drift",
            Self::Grade => "Grade",
        }
    }

    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Beacon => "com.artcraft.beacon",
            Self::Dialogue => "com.artcraft.dialogue",
            Self::Portrait => "com.artcraft.portrait",
            Self::Mend => "com.artcraft.mend",
            Self::Formation => "com.artcraft.formation",
            Self::Pulse => "com.artcraft.pulse",
            Self::Timing => "com.artcraft.timing",
            Self::Motion => "com.artcraft.motion",
            Self::Drift => "com.artcraft.drift",
            Self::Grade => "com.artcraft.grade",
        }
    }

    pub fn host(self) -> &'static str {
        match self {
            Self::Beacon | Self::Timing | Self::Motion | Self::Formation | Self::Drift => "effectcraft",
            Self::Dialogue | Self::Pulse => "filmcraft",
            Self::Portrait | Self::Mend => "photocraft",
            Self::Grade => "RGB grade adapter",
        }
    }

    fn declaration(self) -> String {
        format!(r#"{{"schema":"{SCHEMA_ID}","sdk_pin":"{SDK_PIN}","operation":"{}","host":"{}"}}"#, self.name(), self.host())
    }
}
