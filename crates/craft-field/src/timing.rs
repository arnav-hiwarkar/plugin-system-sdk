//! Frame offsets and keyframe edits. Author expressions only see the item's
//! place in the approved selection. Values, attributes and identifiers stay native.
use crate::Field;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimingMode {
    Shift,
    TrimIn,
    TrimOut,
    Sequence,
    MoveKeys,
    Ease,
    CopyEase,
    CopyValue,
}

impl TimingMode {
    pub const ALL: [Self; 8] =
        [Self::Shift, Self::TrimIn, Self::TrimOut, Self::Sequence, Self::MoveKeys, Self::Ease, Self::CopyEase, Self::CopyValue];
    pub fn keys(self) -> bool {
        matches!(self, Self::MoveKeys | Self::Ease | Self::CopyEase | Self::CopyValue)
    }
    pub fn transfer(self) -> bool {
        matches!(self, Self::CopyEase | Self::CopyValue)
    }
    pub fn uses_frames(self) -> bool {
        !self.transfer() && self != Self::Ease
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Shift => "Shift layers",
            Self::TrimIn => "Trim start",
            Self::TrimOut => "Trim end",
            Self::Sequence => "Sequence layers",
            Self::MoveKeys => "Move selected keys",
            Self::Ease => "Ease selected keys",
            Self::CopyEase => "Copy first key easing",
            Self::CopyValue => "Copy first key value",
        }
    }
    pub fn permission(self) -> &'static str {
        match self {
            Self::Shift => "Move the selected layers in time. Preserve each duration, trim and relative key timing.",
            Self::TrimIn => "Trim the start of selected layers. No source or key edits.",
            Self::TrimOut => "Trim the end of selected layers. No source or key edits.",
            Self::Sequence => "Sequence selected layers in order from the first layer. Move whole spans without changing durations.",
            Self::MoveKeys => "Move selected transform keys only. Collisions and crossings are refused.",
            Self::Ease => "Change temporal easing on selected transform keys only. Preserve key values and times.",
            Self::CopyEase => {
                "Read temporal easing from the first selected key. Replace easing on the remaining selected keys of the same property kind."
            }
            Self::CopyValue => {
                "Read the first selected key value. Replace values on the remaining selected keys of the same property kind. No clipboard access."
            }
        }
    }
}

/// A signed maximum shift, or gap following the previous layer in Sequence.
/// A positive trim removes frames from the selected side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Timing {
    pub mode: TimingMode,
    pub frames: i16,
    pub reverse: bool,
}
impl Default for Timing {
    fn default() -> Self {
        Self { mode: TimingMode::Shift, frames: 12, reverse: false }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TimingStep {
    Frames(i16),
    Ease { incoming: f32, outgoing: f32 },
    Transfer,
}
impl Timing {
    pub const LAYERS: usize = 32;
    pub const KEYS: usize = 128;
    pub const FRAMES: i16 = 600;
    pub fn validate(self) -> Result<(), &'static str> {
        if !(-Self::FRAMES..=Self::FRAMES).contains(&self.frames) {
            return Err("Timing shifts are limited to 600 frames in either direction.");
        }
        if !self.mode.uses_frames() && self.frames != 0 {
            return Err("Set Frames to zero for easing or key transfers.");
        }
        if matches!(self.mode, TimingMode::TrimIn | TimingMode::TrimOut) && self.frames < 0 {
            return Err("Trim can only shorten a layer.");
        }
        if self.mode.transfer() && self.reverse {
            return Err("Transfers always use the first selected key as their source.");
        }
        Ok(())
    }
    pub fn admit(self, count: usize) -> Result<(), &'static str> {
        self.validate()?;
        if count == 0 || count > if self.mode.keys() { Self::KEYS } else { Self::LAYERS } {
            return Err("Choose 1–32 layers or 1–128 selected transform keys for Timing.");
        }
        if count < 2 && (self.mode.transfer() || self.mode == TimingMode::Sequence) {
            return Err("Choose at least two items in selection order.");
        }
        Ok(())
    }
    /// Steps correspond to selection indices. In Sequence the host walks
    /// items in requested order and adds each item's gap after its predecessor.
    pub fn steps(self, field: Option<&Field>, count: usize) -> Result<Vec<TimingStep>, &'static str> {
        self.admit(count)?;
        if self.mode.transfer() {
            if field.is_some() {
                return Err("A direct transfer has no expression.");
            }
            return Ok(vec![TimingStep::Transfer; count]);
        }
        let mut values: Vec<_> = (0..count)
            .map(|i| {
                let fraction = if count == 1 { 1.0 } else { i as f32 / (count - 1) as f32 };
                [fraction; 3]
            })
            .collect();
        if let Some(f) = field {
            f.prepare(count, 1)?.row(0, &mut values)?;
        }
        if self.reverse {
            values.reverse();
        }
        Ok(values
            .into_iter()
            .map(|[a, b, _]| {
                if self.mode == TimingMode::Ease {
                    let [incoming, outgoing] = if field.is_none() { [1. / 3.; 2] } else { [a.max(0.01), b.max(0.01)] };
                    TimingStep::Ease { incoming, outgoing }
                } else {
                    let weight = if field.is_none() && self.mode == TimingMode::Sequence { 1.0 } else { a };
                    TimingStep::Frames((weight * f32::from(self.frames)).round() as i16)
                }
            })
            .collect())
    }
}
