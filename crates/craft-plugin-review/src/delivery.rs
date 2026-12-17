//! A local MP4 proposal. Only the native editor can select a destination or dispatch.
use crate::library::Host;
use serde::{Deserialize, Serialize};
use std::ops::Range;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Delivery {
    /// Display label only.
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub codec: Codec,
    pub signal: Signal,
    pub encoder: Encoder,
    pub range: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Codec {
    H264,
    Hevc,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Signal {
    Rec709,
    Rec2100Pq,
    Rec2100Hlg,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Encoder {
    Software,
    PreferHardware,
    RequireHardware,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Span {
    WorkArea {},
    /// Zero-based source frames, end exclusive.
    Trim {
        start: u32,
        end: u32,
    },
}

/// Native state only. Probe the exact requested codec, signal, size and source rate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub host: Host,
    pub frames: u32,
    pub work_area: Option<Range<u32>>,
    pub signal: Signal,
    pub hardware_available: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    BuiltIn,
    VideoToolbox,
    FilmAuto,
    FilmHevc,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proposal {
    pub request: Delivery,
    pub frames: Range<u32>,
    pub route: Route,
}

fn check_span(start: u32, end: u32) -> Result<(), &'static str> {
    if end <= start || end - start > 108_000 {
        return Err("Select 1 to 108000 frames.");
    }
    Ok(())
}

impl Delivery {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !(1..=64).contains(&self.name.len())
            || !self.name.starts_with(|c: char| c.is_ascii_alphanumeric())
            || !self.name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Err("Use a 1–64 character label beginning with a letter or digit. Only ASCII letters, digits, - and _ are allowed.");
        }
        if [self.width, self.height].iter().any(|&n| !(64..=4096).contains(&n) || n % 2 != 0) || self.width * self.height > 4096 * 2160 {
            return Err("Use even sides of 64–4096 pixels and at most 4096 × 2160 pixels in total.");
        }
        if self.signal != Signal::Rec709 && (self.codec != Codec::Hevc || self.encoder != Encoder::RequireHardware) {
            return Err("HDR requires hardware HEVC Main 10.");
        }
        if let Span::Trim { start, end } = self.range {
            check_span(start, end)?;
        }
        Ok(())
    }

    pub fn propose(&self, target: &Target) -> Result<Proposal, &'static str> {
        self.validate()?;
        if target.signal != self.signal {
            return Err("Match the native output signal exactly.");
        }
        let frames = match self.range {
            Span::Trim { start, end } => start..end,
            Span::WorkArea {} => target.work_area.clone().ok_or("Set a work area first.")?,
        };
        check_span(frames.start, frames.end)?;
        if frames.end > target.frames {
            return Err("The selected range exceeds the source.");
        }
        use Encoder::{PreferHardware, RequireHardware, Software};
        let route = match (target.host, self.codec, self.encoder, target.hardware_available) {
            (Host::EffectCraft, _, Software, _) | (Host::EffectCraft, _, PreferHardware, false) => Route::BuiltIn,
            (Host::EffectCraft, _, _, true) => Route::VideoToolbox,
            (Host::FilmCraft, Codec::H264, Software, _) | (Host::FilmCraft, Codec::H264, PreferHardware, false) => Route::BuiltIn,
            (Host::FilmCraft, Codec::H264, PreferHardware, true) => Route::FilmAuto,
            (Host::FilmCraft, Codec::H264, RequireHardware, _) => {
                return Err("FilmCraft H.264 Auto may fall back to software.");
            }
            (Host::FilmCraft, Codec::Hevc, Software, _) => {
                return Err("FilmCraft has no built-in HEVC encoder.");
            }
            (Host::FilmCraft, Codec::Hevc, _, true) => Route::FilmHevc,
            (Host::EffectCraft | Host::FilmCraft, _, _, _) => {
                return Err("No compatible hardware encoder is available.");
            }
            _ => return Err("Choose EffectCraft or FilmCraft."),
        };
        Ok(Proposal { request: self.clone(), frames, route })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = include_str!("../../../examples/delivery.json");

    fn sample() -> (Delivery, Target) {
        (
            serde_json::from_str(SAMPLE).unwrap(),
            Target { host: Host::EffectCraft, frames: 144, work_area: Some(0..1), signal: Signal::Rec709, hardware_available: false },
        )
    }

    #[test]
    fn strict_and_bounded() {
        for json in [
            SAMPLE.replace("\"name\"", "\"path\":\"x\",\"name\""),
            SAMPLE.replace("\"start\"", "\"dispatch\":true,\"start\""),
            SAMPLE.replace("H264", "Auto"),
        ] {
            assert!(serde_json::from_str::<Delivery>(&json).is_err());
        }
        let (mut d, _) = sample();
        for label in ["", "../x", "a\\b", "[compName]", "x.mp4", "a:b", "a\n"] {
            d.name = label.into();
            assert!(d.validate().is_err());
        }
        d.name = "A".into();
        for width in [0, 65, 4098, u32::MAX] {
            d.width = width;
            assert!(d.validate().is_err());
        }
        d.width = 4096;
        d.height = 4096;
        assert!(d.validate().is_err());
    }

    #[test]
    fn resolves_without_clamping() {
        let (mut d, mut t) = sample();
        assert_eq!(d.propose(&t).unwrap().frames, 24..144);
        t.frames = 143;
        assert!(d.propose(&t).is_err());
        d.range = Span::WorkArea {};
        assert_eq!(d.propose(&t).unwrap().frames, 0..1);
        t.frames = u32::MAX;
        for area in [None, Some(1..1), Some(0..108_001), Some(Range { start: u32::MAX, end: 1 })] {
            t.work_area = area;
            assert!(d.propose(&t).is_err());
        }
    }

    #[test]
    fn host_fallback_is_explicit() {
        let (mut d, mut t) = sample();
        assert_eq!(d.propose(&t).unwrap().route, Route::BuiltIn);
        t.hardware_available = true;
        assert_eq!(d.propose(&t).unwrap().route, Route::VideoToolbox);
        t.host = Host::FilmCraft;
        assert_eq!(d.propose(&t).unwrap().route, Route::FilmAuto);
        d.encoder = Encoder::RequireHardware;
        assert!(d.propose(&t).is_err());
        d.codec = Codec::Hevc;
        assert_eq!(d.propose(&t).unwrap().route, Route::FilmHevc);
        d.encoder = Encoder::Software;
        assert!(d.propose(&t).is_err());
        t.host = Host::PhotoCraft;
        assert!(d.propose(&t).is_err());
    }

    #[test]
    fn hdr_never_downgrades() {
        let (mut d, mut t) = sample();
        d.signal = Signal::Rec2100Pq;
        assert!(d.validate().is_err());
        d.codec = Codec::Hevc;
        assert!(d.validate().is_err());
        d.encoder = Encoder::RequireHardware;
        t.signal = d.signal;
        for host in [Host::EffectCraft, Host::FilmCraft] {
            t.host = host;
            t.hardware_available = false;
            assert!(d.propose(&t).is_err());
            t.hardware_available = true;
            assert!(d.propose(&t).is_ok());
            t.signal = Signal::Rec2100Hlg;
            assert!(d.propose(&t).is_err());
            t.signal = d.signal;
        }
    }
}
