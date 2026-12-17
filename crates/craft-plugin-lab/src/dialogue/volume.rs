use super::{Cut, WINDOW};
use std::ops::Range;

/// Picture and optional volume proposals share one pass over the approved microphone measurements.
pub struct Analysis {
    pub cuts: Vec<Cut>,
    pub automation: Option<Automation>,
}

struct Cue {
    amplitude: f32,
    depth: f32,
    attack: f32,
    release: f32,
}

/// Per-window limits derived from the field, without source samples, paths or clip references.
pub struct Automation {
    cues: Vec<Cue>,
}

/// Relative to the start of the measured microphones, at 48 kHz. Reduction is nonnegative.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VolumeKey {
    pub sample: usize,
    pub reduction_db: f32,
}

impl Automation {
    pub const MAX_KEYS: usize = 2048;

    pub(super) fn new(windows: usize) -> Self {
        Self { cues: Vec::with_capacity(windows) }
    }

    pub(super) fn push(&mut self, levels: [f32; 2], weights: [f32; 3], shape: [f32; 3]) {
        let [a, b, gate] = weights;
        let amplitude = if gate >= 0.5 { (levels[0] * a).max(levels[1] * b) } else { 0.0 };
        let [depth, attack, release] = shape;
        self.cues.push(Cue { amplitude, depth, attack: 1.0 + 9.0 * attack, release: 1.0 + 9.0 * release });
    }

    pub fn samples(&self) -> usize {
        self.cues.len() * WINDOW
    }

    /// Limit each change by its attack or release time, with unchanged levels at both crop edges.
    /// The clip range is half open. Reject excessive automation instead of silently losing keys.
    pub fn keys(&self, range: Range<usize>, floor_db: f32, reduction_db: f32, cancelled: impl Fn() -> bool) -> Result<Vec<VolumeKey>, &'static str> {
        if range.end > self.samples() || range.len() < 2 * WINDOW || !(-90.0..=-6.0).contains(&floor_db) || !(1.0..=24.0).contains(&reduction_db) {
            return Err("Choose a measured span of at least 200 ms, a threshold from -90 to -6 dBFS and a reduction from 1 to 24 dB.");
        }
        let floor = 10.0f32.powf(floor_db / 20.0);
        let end = range.end - 1;
        let mut keys: Vec<VolumeKey> = Vec::with_capacity((range.len() / WINDOW + 3).min(Self::MAX_KEYS));
        let mut previous = range.start;
        let mut depth = 0.0f32;
        let mut add = |sample: usize, value: f32| -> Result<(), &'static str> {
            let key = VolumeKey { sample, reduction_db: value * reduction_db };
            if let [.., a, b] = keys.as_mut_slice()
                && a.reduction_db == key.reduction_db
                && b.reduction_db == key.reduction_db
            {
                *b = key;
                return Ok(());
            }
            if keys.len() >= Self::MAX_KEYS {
                return Err("The Volume curve needs more than 2048 keys. Trim the overlap or simplify its controls.");
            }
            keys.push(key);
            Ok(())
        };
        add(previous, 0.0)?;
        for (index, cue) in self.cues.iter().enumerate().take(range.end.div_ceil(WINDOW)).skip(range.start / WINDOW) {
            if cancelled() {
                return Err("Volume preview cancelled.");
            }
            let sample = index * WINDOW + WINDOW / 2;
            if sample <= range.start || sample >= end {
                continue;
            }
            let request = if cue.amplitude >= floor { cue.depth } else { 0.0 };
            let elapsed = (sample - previous) as f32 / WINDOW as f32;
            let tail = (end - sample) as f32 / WINDOW as f32;
            depth = request.clamp(depth - elapsed / cue.release, depth + elapsed / cue.attack).min(tail / cue.release);
            add(sample, depth)?;
            previous = sample;
        }
        add(end, 0.0)?;
        if cancelled() {
            return Err("Volume preview cancelled.");
        }
        Ok(keys)
    }
}
