//! Borrowed Glow1 recipe checks only. No package encoding or build authority.

use crate::id::ExtensionId;
use std::fmt;

#[derive(Debug, Clone, Copy)]
pub struct Declaration<'a> {
    pub shape: &'a str,
    pub id: &'a str,
    pub entry: &'a str,
    pub inputs: usize,
    pub outputs: usize,
    pub strength: Strength<'a>,
    pub finishes: &'a [&'a str],
    pub operations: &'a [Operation<'a>],
    pub extra_fields: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct Strength<'a> {
    pub key: &'a str,
    pub kind: &'a str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct Operation<'a> {
    pub name: &'a str,
    pub version: u32,
    /// Operand count in the supplied frame, independent of the available slice.
    pub declared_len: usize,
    pub operands: &'a [Operand<'a>],
}

#[derive(Debug, Clone, Copy)]
pub enum Operand<'a> {
    Source,
    Bright,
    Spread,
    Float(f32),
    Pixels(f32),
    Slot(&'a str),
    Mode(&'a str),
    UnknownTag(&'a str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlowValidationError<'a> {
    Framing,
    Shape(&'a str),
    Identity,
    Unknown { name: &'a str, version: u32 },
    Unsupported { name: &'a str, version: u32 },
    Structure,
    Schema,
    Threshold,
    Sigma,
    Light,
    Finishes,
    Gain,
}

impl fmt::Display for GlowValidationError<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use GlowValidationError::*;
        f.write_str(match self {
            Framing => "Malformed or oversized Glow declaration.",
            Shape(tag) => return write!(f, "Unsupported recipe {tag}."),
            Identity => "Invalid Glow identity.",
            Unknown { name, version } => return write!(f, "Unknown Glow operation {name}@{version}."),
            Unsupported { name, version } => return write!(f, "Unsupported Glow version {name}@{version}. Expected {name}@1."),
            Structure => "Expected glow with source → bright → blur → light(source, spread, strength, Halo) → out only.",
            Schema => "Expected strength f32 [0,1] default 1.",
            Threshold => "Expected bright threshold 0.8.",
            Sigma => "Expected blur sigma 24 px.",
            Light => "Expected light Halo with strength.",
            Finishes => "Invalid Glow finish list.",
            Gain => "Invalid Glow strength. Expected a finite value from 0 to 1.",
        })
    }
}

impl std::error::Error for GlowValidationError<'_> {}

fn valid_name(name: &str) -> bool {
    (1..=64).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

fn framed(d: &Declaration<'_>) -> bool {
    if d.operations.len() > 32 || d.finishes.len() > 32 {
        return false;
    }
    let mut remaining = 65_536usize;
    for op in d.operations {
        if op.declared_len != op.operands.len() || op.declared_len > remaining || !valid_name(op.name) {
            return false;
        }
        remaining -= op.declared_len;
        for arg in op.operands {
            if let Operand::Mode(s) | Operand::Slot(s) | Operand::UnknownTag(s) = arg
                && !valid_name(s)
            {
                return false;
            }
        }
    }
    [d.shape, d.id, d.entry, d.strength.key, d.strength.kind].into_iter().chain(d.finishes.iter().copied()).all(valid_name)
}

/// Checks a bounded recipe against the expected private extension ID and current strength.
/// Success does not verify package bytes, ownership, or activation.
pub fn validate_recipe<'a>(d: &Declaration<'a>, owner: &ExtensionId, gain: f32) -> Result<(), GlowValidationError<'a>> {
    use GlowValidationError::*;
    use Operand::{Bright, Float, Mode, Pixels, Slot, Source, Spread};

    if !framed(d) {
        return Err(Framing);
    }
    if d.shape != "Glow1" {
        return Err(Shape(d.shape));
    }
    if d.id != owner.as_str() || owner.in_first_party_namespace() {
        return Err(Identity);
    }
    for &Operation { name, version, .. } in d.operations {
        if !matches!(name, "bright" | "blur" | "light") {
            return Err(Unknown { name, version });
        }
        if version != 1 {
            return Err(Unsupported { name, version });
        }
    }
    let [bright, blur, light] = d.operations else { return Err(Structure) };
    if d.entry != "glow" || d.inputs != 1 || d.outputs != 1 || d.extra_fields || [bright.name, blur.name, light.name] != ["bright", "blur", "light"] {
        return Err(Structure);
    }
    let ([Source, Float(t)], [Bright, Pixels(sigma)], [Source, Spread, Slot("strength"), Mode(mode)]) =
        (bright.operands, blur.operands, light.operands)
    else {
        return Err(Structure);
    };

    let s = d.strength;
    if s.key != "strength" || s.kind != "f32" || s.min.to_bits() != 0 || s.max != 1. || s.default != 1. {
        return Err(Schema);
    }
    if t.to_bits() != 0x3f4ccccd {
        return Err(Threshold);
    }
    if *sigma != 24. {
        return Err(Sigma);
    }
    if *mode != "Halo" {
        return Err(Light);
    }
    let mut remaining = ["exact", "EC255", "PC255"].into_iter();
    if d.finishes.is_empty() || !d.finishes.iter().all(|finish| remaining.any(|name| name == *finish)) {
        return Err(Finishes);
    }
    if !(0.0..=1.0).contains(&gain) {
        return Err(Gain);
    }
    Ok(())
}
