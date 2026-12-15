//! Pure reader and encoder for the private, data-only Glow1 profile.

use craft_ext_core::glow::{Declaration, GlowValidationError, Operand, Operation, Strength, validate_recipe};
use craft_ext_core::id::ExtensionId;
use sha2::{Digest, Sha256};
use std::fmt;

pub const SCHEMA_ID: &str = "craft.glow.strength.1";

/// Result of comparing a test receipt. All three outcomes leave the import Off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[must_use]
pub enum ReceiptComparison {
    Invalid,
    Mismatch,
    Match,
}

const MAX_DECLARATION: usize = 65_536;
const OVERHEAD: usize = 114;
pub const MAX_PACKAGE_BYTES: usize = MAX_DECLARATION + OVERHEAD;
const FINISHES: [&str; 3] = ["exact", "EC255", "PC255"];

#[derive(Debug)]
pub struct Error(String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<GlowValidationError<'_>> for Error {
    fn from(value: GlowValidationError<'_>) -> Self {
        Self(value.to_string())
    }
}

#[derive(Debug)]
pub struct Package {
    bytes: Box<[u8]>,
    digest: String,
    id: ExtensionId,
    version: [u32; 3],
    sdk_pin: String,
    finishes: Vec<&'static str>,
}

impl Package {
    /// Seal a fixed recipe and read it back with the supplied template revision.
    pub fn encode(id: &str, version: [u32; 3], sdk_pin: &str, finishes: &[&str]) -> Result<Self, Error> {
        let id = private_id(id)?;
        check_pin(sdk_pin.as_bytes(), sdk_pin)?;
        if finishes.len() > FINISHES.len() {
            return Err(GlowValidationError::Finishes.into());
        }
        let mut data = Vec::new();
        name(&mut data, "Glow1");
        name(&mut data, id.as_str());
        for component in version {
            data.extend(component.to_le_bytes());
        }
        data.extend(sdk_pin.as_bytes());
        name(&mut data, "glow");
        name(&mut data, SCHEMA_ID);
        data.push(1);
        for value in [0.0_f32, 1.0, 1.0] {
            data.extend(value.to_le_bytes());
        }
        data.push(finishes.len() as u8);
        for finish in finishes {
            let index = FINISHES.iter().position(|item| item == finish).ok_or(GlowValidationError::Finishes)?;
            data.push(index as u8 + 1);
        }
        data.push(3);
        for (op, payload) in [("bright", [0, 1, 0xcd, 0xcc, 0x4c, 0x3f]), ("blur", [1, 2, 0, 0, 0xc0, 0x41]), ("light", [0, 2, 3, 0, 4, 1])] {
            name(&mut data, op);
            data.extend(1u32.to_le_bytes());
            data.extend(6u32.to_le_bytes());
            data.extend(payload);
        }
        let (mut bytes, trailer) = wrapper(&data);
        bytes.extend(data);
        bytes.extend(trailer);
        Self::read(&bytes, sdk_pin)
    }

    /// Validate the complete file against a locally supported SDK revision.
    /// This establishes byte identity only. It grants no ownership or activation.
    pub fn read(bytes: &[u8], supported_pin: &str) -> Result<Self, Error> {
        use GlowValidationError::{Framing, Shape};
        if !(OVERHEAD + 1..=MAX_PACKAGE_BYTES).contains(&bytes.len()) {
            return Err(Framing.into());
        }
        let (header, rest) = bytes.split_at(38);
        let (data, trailer) = rest.split_at(bytes.len() - OVERHEAD);
        let (local, end) = wrapper(data);
        if header != local || trailer != end {
            return Err(Framing.into());
        }

        let mut input = Input(data);
        let shape = input.name()?;
        let id = input.name()?;
        let version = [input.word()?, input.word()?, input.word()?];
        let pin = input.take(40)?;
        let entry = input.name()?;
        let schema = input.name()?;
        let kind = input.byte()?;
        let [min, max, default] = [input.word()?, input.word()?, input.word()?].map(f32::from_bits);
        let count = input.byte()?;
        let codes = input.take(usize::from(count))?;
        let records = input.byte()?;
        if records > 32 {
            return Err(Framing.into());
        }
        let mut raw = Vec::with_capacity(usize::from(records));
        for _ in 0..records {
            let name = input.name()?;
            let version = input.word()?;
            let len = usize::try_from(input.word()?).map_err(|_| Framing)?;
            raw.push((name, version, input.take(len)?));
        }
        if !input.0.is_empty() {
            return Err(Framing.into());
        }
        if shape != "Glow1" {
            return Err(Shape(shape).into());
        }
        let id = private_id(id)?;
        check_pin(pin, supported_pin)?;

        let finishes = match codes.len() {
            4.. => Vec::new(),
            _ => codes
                .iter()
                .map(|&code| match code {
                    1..=3 => FINISHES[usize::from(code - 1)],
                    _ => "invalid",
                })
                .collect(),
        };
        let operands: Vec<_> = raw.iter().map(|&(name, _, bytes)| decode(name, bytes)).collect();
        let operations: Vec<_> = raw
            .iter()
            .zip(&operands)
            .map(|(&(name, version, _), args)| Operation { name, version, declared_len: args.len(), operands: args })
            .collect();
        let declaration = Declaration {
            shape,
            id: id.as_str(),
            entry,
            inputs: 1,
            outputs: 1,
            strength: Strength { key: if schema == SCHEMA_ID { "strength" } else { "invalid" }, kind: "f32", min, max, default },
            finishes: &finishes,
            operations: &operations,
            extra_fields: kind != 1,
        };
        validate_recipe(&declaration, &id, 1.0)?;
        Ok(Self {
            bytes: bytes.into(),
            digest: Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect(),
            id,
            version,
            sdk_pin: supported_pin.to_owned(),
            finishes,
        })
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub fn digest(&self) -> &str {
        &self.digest
    }

    /// Compare a pasted Test line to this retained package while the editor stays Off.
    /// This only compares identities. It cannot authenticate the line or grant Enable.
    /// Recheck against the current import and input when handling any queued request.
    pub fn compare_test_line(&self, line: &str) -> ReceiptComparison {
        use ReceiptComparison::{Invalid, Match, Mismatch};
        let pair = line.strip_suffix('\n').unwrap_or(line);
        // 64 hex digits, one space, the schema prefix and at most ten u32 digits.
        const PREFIX: &str = "craft.glow.strength.";
        if pair.len() > 64 + 1 + PREFIX.len() + 10 {
            return Invalid;
        }
        let Some((digest, schema)) = pair.split_once(' ') else { return Invalid };
        if digest.len() != 64 || !digest.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return Invalid;
        }
        let Some(suffix) = schema.strip_prefix(PREFIX) else { return Invalid };
        if suffix.starts_with(['0', '+']) || suffix.parse::<u32>().is_err() {
            return Invalid;
        }
        if digest == self.digest() && schema == SCHEMA_ID { Match } else { Mismatch }
    }

    pub fn id(&self) -> &str {
        self.id.as_str()
    }
    pub fn version(&self) -> [u32; 3] {
        self.version
    }
    pub fn sdk_pin(&self) -> &str {
        &self.sdk_pin
    }
    pub fn finishes(&self) -> &[&'static str] {
        &self.finishes
    }
}

fn private_id(text: &str) -> Result<ExtensionId, Error> {
    let id = ExtensionId::new(text).map_err(|_| GlowValidationError::Identity)?;
    if id.in_first_party_namespace() {
        return Err(GlowValidationError::Identity.into());
    }
    Ok(id)
}

fn check_pin(pin: &[u8], supported: &str) -> Result<(), Error> {
    if pin.len() != 40 || pin != supported.as_bytes() || !pin.iter().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return Err(Error("Invalid or unsupported Glow SDK revision.".into()));
    }
    Ok(())
}

fn name(out: &mut Vec<u8>, value: &str) {
    out.push(value.len() as u8);
    out.extend(value.as_bytes());
}

fn decode(name: &str, bytes: &[u8]) -> Vec<Operand<'static>> {
    use Operand::*;
    match (name, bytes) {
        ("bright", &[0, 1, a, b, c, d]) => vec![Source, Float(f32::from_le_bytes([a, b, c, d]))],
        ("blur", &[1, 2, a, b, c, d]) => vec![Bright, Pixels(f32::from_le_bytes([a, b, c, d]))],
        ("light", &[0, 2, 3, slot, 4, mode]) => vec![Source, Spread, Slot("strength"), Mode(if (slot, mode) == (0, 1) { "Halo" } else { "invalid" })],
        _ => Vec::new(),
    }
}

struct Input<'a>(&'a [u8]);

impl<'a> Input<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8], Error> {
        let (head, tail) = self.0.split_at_checked(len).ok_or(GlowValidationError::Framing)?;
        self.0 = tail;
        Ok(head)
    }

    fn byte(&mut self) -> Result<u8, Error> {
        let (&byte, rest) = self.0.split_first().ok_or(GlowValidationError::Framing)?;
        self.0 = rest;
        Ok(byte)
    }

    fn word(&mut self) -> Result<u32, Error> {
        let (word, rest) = self.0.split_first_chunk().ok_or(GlowValidationError::Framing)?;
        self.0 = rest;
        Ok(u32::from_le_bytes(*word))
    }

    fn name(&mut self) -> Result<&'a str, Error> {
        let len = self.byte()?;
        let bytes = self.take(usize::from(len))?;
        if !(1..=64).contains(&len) || !bytes.iter().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-')) {
            return Err(GlowValidationError::Framing.into());
        }
        str::from_utf8(bytes).map_err(|_| GlowValidationError::Framing.into())
    }
}

fn wrapper(data: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let n = data.len() as u32;
    let mut crc = u32::MAX;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ if crc & 1 == 1 { 0xedb88320 } else { 0 };
        }
    }
    let mut common = Vec::new();
    for word in [10u16, 0, 0, 0, 0x21] {
        common.extend(word.to_le_bytes());
    }
    for word in [!crc, n, n] {
        common.extend(word.to_le_bytes());
    }
    common.extend([8, 0, 0, 0]);
    let mut local = b"PK\x03\x04".to_vec();
    local.extend(&common);
    local.extend(b"craft.v1");
    let mut trailer = b"PK\x01\x02\x0a\x00".to_vec();
    trailer.extend(common);
    trailer.extend([0; 14]);
    trailer.extend(b"craft.v1PK\x05\x06");
    trailer.extend([0, 0, 0, 0, 1, 0, 1, 0]);
    trailer.extend(54u32.to_le_bytes());
    trailer.extend((38 + n).to_le_bytes());
    trailer.extend([0, 0]);
    (local, trailer)
}

#[cfg(test)]
mod tests;
