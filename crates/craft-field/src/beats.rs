//! Constant-tempo proposals in the submitted stream's sample clock.
use crate::cues::{CueError, MAX_AUDIO_SECONDS, Markers, OnsetControls, Onsets};
use serde::{Deserialize, Serialize};
use std::ops::Range;

const MIN_HITS: usize = 6;
const PROBES: usize = 128;
const BINS: usize = 32;
const SHORTLIST: usize = 8;
pub const MAX_BEATS: usize = 28_800;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Beats {
    pub onset: OnsetControls,
    pub min_bpm: u16,
    pub max_bpm: u16,
}

impl Default for Beats {
    fn default() -> Self {
        Self { onset: OnsetControls { threshold: 0.5, spacing_ms: 100 }, min_bpm: 60, max_bpm: 180 }
    }
}

impl Beats {
    pub fn validate(&self) -> Result<(), &'static str> {
        Onsets::new(8000, self.onset).map_err(|_| "Invalid onset threshold or spacing.")?;
        if self.min_bpm < 40 || self.max_bpm > 240 || self.min_bpm > self.max_bpm {
            return Err("Expected 40 <= min_bpm <= max_bpm <= 240.");
        }
        Ok(())
    }

    pub fn start(&self, rate: u32) -> Result<Analyzer, CueError> {
        self.validate().map_err(|_| CueError::Controls)?;
        Ok(Analyzer { controls: *self, detector: Onsets::new(rate, self.onset)?, frames: 0 })
    }

    /// Reuse a completed detection with its original stream length.
    pub fn estimate(&self, attacks: &Markers, frames: u64, mut cancelled: impl FnMut() -> bool) -> Result<Option<Estimate>, CueError> {
        self.validate().map_err(|_| CueError::Controls)?;
        check(&mut cancelled)?;
        let rate = attacks.sample_rate();
        let samples = attacks.samples();
        if frames == 0 || frames > u64::from(rate) * MAX_AUDIO_SECONDS || samples.last().is_some_and(|&s| s >= frames) {
            return Err(CueError::Timing);
        }
        if samples.len() < MIN_HITS {
            return Ok(None);
        }
        let mut best = None;
        for seed in shortlist(samples, rate, self, &mut cancelled)? {
            if seed.score == 0 {
                continue;
            }
            if let Some(fit) = refine(samples, rate, self, seed, &mut cancelled)?
                && best.as_ref().is_none_or(|old: &Estimate| fit.confidence > old.confidence)
            {
                best = Some(fit);
            }
        }
        check(&mut cancelled)?;
        Ok(best)
    }
}

pub struct Analyzer {
    controls: Beats,
    detector: Onsets,
    frames: u64,
}

impl Analyzer {
    pub fn push(&mut self, mono: &[f32], cancelled: impl FnMut() -> bool) -> Result<(), CueError> {
        self.detector.push(mono, cancelled)?;
        self.frames += mono.len() as u64;
        Ok(())
    }

    pub fn finish(self, mut cancelled: impl FnMut() -> bool) -> Result<Analysis, CueError> {
        let attacks = self.detector.finish(&mut cancelled)?;
        let estimate = self.controls.estimate(&attacks, self.frames, cancelled)?;
        Ok(Analysis { attacks, frames: self.frames, estimate })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Analysis {
    pub attacks: Markers,
    pub frames: u64,
    pub estimate: Option<Estimate>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Estimate {
    pub tempo: Tempo,
    /// Alignment and coverage in 0..=1, not a probability.
    pub confidence: f64,
    pub matched: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tempo {
    pub micro_bpm: u64,
    /// Any beat inside the stream, in zero-based samples.
    pub anchor: u64,
}

impl Estimate {
    /// Both alternatives keep the fitted anchor. Neither is a second observation.
    pub fn alternatives(&self) -> [Tempo; 2] {
        let tempo = self.tempo;
        [Tempo { micro_bpm: tempo.micro_bpm.div_ceil(2), ..tempo }, Tempo { micro_bpm: tempo.micro_bpm.saturating_mul(2), ..tempo }]
    }
}

fn check(cancelled: &mut impl FnMut() -> bool) -> Result<(), CueError> {
    if cancelled() { Err(CueError::Cancelled) } else { Ok(()) }
}

#[derive(Clone, Copy, Default)]
struct Seed {
    score: u64,
    bpm: f64,
    phase: f64,
}

// At most 144001 frequency trials over an hour. Sample the entire span.
// Adjacent trials differ by at most 1/12 cycle at the last attack.
fn shortlist(samples: &[u64], rate: u32, controls: &Beats, cancelled: &mut impl FnMut() -> bool) -> Result<[Seed; SHORTLIST], CueError> {
    let first = samples[0];
    let span = samples[samples.len() - 1] - first;
    let minute = f64::from(rate) * 60.0;
    let lo = f64::from(controls.min_bpm);
    let width = f64::from(controls.max_bpm - controls.min_bpm);
    let steps = (width * span as f64 * 12.0 / minute).ceil() as usize;
    let count = samples.len().min(PROBES);
    let mut probes = [0.0; PROBES];
    for (i, probe) in probes[..count].iter_mut().enumerate() {
        *probe = (samples[i * (samples.len() - 1) / (count - 1)] - first) as f64;
    }
    let mut top = [Seed::default(); SHORTLIST];
    for i in 0..=steps {
        if i % 16 == 0 {
            check(cancelled)?;
        }
        let bpm = lo + width * i as f64 / steps.max(1) as f64;
        let frequency = bpm / minute;
        let mut bins = [0_u32; BINS];
        for &probe in &probes[..count] {
            let bin = ((probe * frequency * BINS as f64).round() as usize) % BINS;
            bins[bin] += 1;
        }
        let mut peak = 0;
        let mut phase = 0;
        for (j, &center) in bins.iter().enumerate() {
            let mut weight = center * 4;
            for d in 1..4 {
                weight += (4 - d as u32) * (bins[(j + d) % BINS] + bins[(j + BINS - d) % BINS]);
            }
            if weight > peak {
                peak = weight;
                phase = j;
            }
        }
        // Penalize empty beats and excess subdivisions equally.
        let slots = (span as f64 * frequency).round() as u64 + 1;
        let hits = samples.len() as u64;
        let score = u64::from(peak) * 1_000_000 * slots.min(hits) / slots.max(hits);
        let pos = top.partition_point(|entry| entry.score >= score);
        if pos < SHORTLIST {
            top[pos..].rotate_right(1);
            top[pos] = Seed { score, bpm, phase: phase as f64 / BINS as f64 };
        }
    }
    Ok(top)
}

// Refit the line sample = intercept + beat * period, counting at most
// one attack per slot. Then measure agreement on the complete input.
fn refine(samples: &[u64], rate: u32, controls: &Beats, seed: Seed, cancelled: &mut impl FnMut() -> bool) -> Result<Option<Estimate>, CueError> {
    let minute = f64::from(rate) * 60.0;
    let mut period = minute / seed.bpm;
    let mut origin = samples[0] as f64 + seed.phase * period;
    let mut previous = None;
    let (mut n, mut x, mut y, mut xx, mut xy) = (0_usize, 0.0, 0.0, 0.0, 0.0);
    for (i, &sample) in samples.iter().enumerate() {
        if i % 128 == 0 {
            check(cancelled)?;
        }
        let t = sample as f64;
        let beat = ((t - origin) / period).round();
        if previous == Some(beat) || (t - origin - beat * period).abs() > period * 0.125 {
            continue;
        }
        previous = Some(beat);
        n += 1;
        x += beat;
        y += t;
        xx += beat * beat;
        xy += beat * t;
    }
    if n < MIN_HITS {
        return Ok(None);
    }
    let count = n as f64;
    period = ((count * xy - x * y) / (count * xx - x * x)).clamp(minute / f64::from(controls.max_bpm), minute / f64::from(controls.min_bpm));
    origin = (y - period * x) / count;
    let tolerance = (period * 0.1).min(f64::from(rate) * 0.045);
    let mut matched = 0;
    let mut quality = 0.0;
    previous = None;
    for (i, &sample) in samples.iter().enumerate() {
        if i % 128 == 0 {
            check(cancelled)?;
        }
        let delta = sample as f64 - origin;
        let beat = (delta / period).round();
        let error = (delta - beat * period).abs();
        if previous != Some(beat) && error <= tolerance {
            matched += 1;
            quality += 1.0 - 0.5 * error / tolerance;
            previous = Some(beat);
        }
    }
    let slots = ((samples[samples.len() - 1] as f64 - origin) / period).round() - ((samples[0] as f64 - origin) / period).round() + 1.0;
    let confidence = 2.0 * quality / (samples.len() as f64 + slots);
    if matched < MIN_HITS || confidence < 0.72 {
        return Ok(None);
    }
    // A central anchor stays in bounds even with a partial first beat.
    let anchor = (origin + (x / count).round() * period).round() as u64;
    Ok(Some(Estimate { tempo: Tempo { micro_bpm: (minute * 1_000_000.0 / period).round() as u64, anchor }, confidence, matched }))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grid {
    rate: u32,
    frames: u64,
    samples: Vec<u64>,
}

impl Tempo {
    /// Extend in both directions. Round each absolute offset independently.
    pub fn grid(self, rate: u32, frames: u64, mut cancelled: impl FnMut() -> bool) -> Result<Grid, CueError> {
        check(&mut cancelled)?;
        if !(8000..=192000).contains(&rate) || !(20_000_000..=480_000_000).contains(&self.micro_bpm) {
            return Err(CueError::Controls);
        }
        if frames > u64::from(rate) * MAX_AUDIO_SECONDS || self.anchor >= frames {
            return Err(CueError::Timing);
        }
        let numerator = i64::from(rate) * 60_000_000;
        let denominator = self.micro_bpm as i64;
        // Largest product is below 3.4e17. Start one beat before sample zero.
        let anchor = self.anchor as i64 * denominator;
        let mut index = -(anchor / numerator) - 1;
        let mut samples = Vec::new();
        loop {
            if index % 128 == 0 {
                check(&mut cancelled)?;
            }
            let sample = (anchor + index * numerator + denominator / 2).div_euclid(denominator);
            if sample >= frames as i64 {
                break;
            }
            if sample >= 0 {
                if samples.len() == MAX_BEATS {
                    return Err(CueError::Capacity);
                }
                samples.push(sample as u64);
            }
            index += 1;
        }
        check(&mut cancelled)?;
        Ok(Grid { rate, frames, samples })
    }
}

impl Grid {
    pub fn sample_rate(&self) -> u32 {
        self.rate
    }
    pub fn frames(&self) -> u64 {
        self.frames
    }
    pub fn samples(&self) -> &[u64] {
        &self.samples
    }

    pub fn seconds(&self) -> impl ExactSizeIterator<Item = f64> + '_ {
        self.samples.iter().map(|&s| s as f64 / f64::from(self.rate))
    }

    /// Partition the full stream at every interior marker, including edge scraps.
    pub fn cuts(&self) -> impl Iterator<Item = Range<u64>> + '_ {
        let mut start = 0;
        self.samples.iter().copied().filter(|&s| s != 0).chain(std::iter::once(self.frames)).map(move |end| {
            let range = start..end;
            start = end;
            range
        })
    }

    /// Replace a zero-based marker index range. Empty ranges insert, empty
    /// replacements delete. Invalid or cancelled edits leave the original intact.
    pub fn corrected(&self, indices: Range<usize>, replacement: &[u64], mut cancelled: impl FnMut() -> bool) -> Result<Self, CueError> {
        check(&mut cancelled)?;
        if indices.start > indices.end || indices.end > self.samples.len() {
            return Err(CueError::Timing);
        }
        let retained = self.samples.len() - indices.len();
        if replacement.len() > MAX_BEATS - retained {
            return Err(CueError::Capacity);
        }
        let mut samples = Vec::with_capacity(retained + replacement.len());
        for (i, &s) in self.samples[..indices.start].iter().chain(replacement).chain(&self.samples[indices.end..]).enumerate() {
            if i % 128 == 0 {
                check(&mut cancelled)?;
            }
            if s >= self.frames || samples.last().is_some_and(|&last| last >= s) {
                return Err(CueError::Timing);
            }
            samples.push(s);
        }
        check(&mut cancelled)?;
        Ok(Self { rate: self.rate, frames: self.frames, samples })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn analyze(hits: &[usize], chunk: usize) -> Analysis {
        let mut pcm = vec![0.0; 40_000];
        for &hit in hits {
            pcm[hit] = -1.0;
        }
        let mut analyzer = Beats::default().start(8000).unwrap();
        for block in pcm.chunks(chunk) {
            analyzer.push(block, || false).unwrap();
        }
        analyzer.finish(|| false).unwrap()
    }

    #[test]
    fn missing_pulse_and_leading_silence() {
        let hits = [321, 4321, 8321, 16321, 20321, 24321, 28321, 32321, 36321];
        let analysis = analyze(&hits, 127);
        assert_eq!(analysis, analyze(&hits, 4096));
        let fit = analysis.estimate.unwrap();
        assert_eq!(fit.tempo.micro_bpm, 120_000_000);
        assert_eq!(fit.matched, 9);
        assert!((0.94..0.95).contains(&fit.confidence));
        assert_eq!(fit.alternatives().map(|t| t.micro_bpm), [60_000_000, 240_000_000]);
        let grid = fit.tempo.grid(8000, analysis.frames, || false).unwrap();
        assert_eq!(grid.samples(), &[321, 4321, 8321, 12321, 16321, 20321, 24321, 28321, 32321, 36321]);
        assert_eq!(grid.seconds().nth(3), Some(12321.0 / 8000.0));
        assert_eq!(grid.cuts().last(), Some(36321..40000));
    }

    #[test]
    fn no_tempo_for_weak_evidence() {
        for hits in [&[][..], &[0, 4000, 8000, 12000, 16000], &[0, 1000, 2000, 3000, 4000, 5000, 6000]] {
            assert_eq!(analyze(hits, 512).estimate, None);
        }
    }

    #[test]
    fn jitter_and_fractional_tempo() {
        let hits: Vec<_> = (0..9).map(|i| (200.0 + i as f64 * 480000.0 / 123.45).round() as usize + (i % 2) * 40).collect();
        let fit = analyze(&hits, 333).estimate.unwrap();
        assert!(fit.tempo.micro_bpm.abs_diff(123_450_000) < 100_000);
        assert!(fit.confidence > 0.9);
    }

    #[test]
    fn edits_are_atomic_and_cuts_cover_stream() {
        let grid = Tempo { micro_bpm: 120_000_000, anchor: 4000 }.grid(8000, 12000, || false).unwrap();
        assert_eq!(grid.samples(), &[0, 4000, 8000]);
        assert_eq!(grid.corrected(1..2, &[8000], || false), Err(CueError::Timing));
        assert_eq!(grid.corrected(3..3, &[12000], || false), Err(CueError::Timing));
        assert_eq!(grid.corrected(0..1, &[], || true), Err(CueError::Cancelled));
        let moved = grid.corrected(1..2, &[3999], || false).unwrap();
        let added = moved.corrected(2..2, &[5000], || false).unwrap();
        let deleted = added.corrected(3..4, &[], || false).unwrap();
        assert_eq!(deleted.cuts().collect::<Vec<_>>(), [0..3999, 3999..5000, 5000..12000]);
        assert_eq!(grid.samples()[1], 4000);
    }

    #[test]
    fn limits_and_cancellation() {
        assert!(Beats { min_bpm: 200, ..Beats::default() }.validate().is_err());
        let tempo = Tempo { micro_bpm: 480_000_000, anchor: 0 };
        let frames = 192000 * 3600;
        assert_eq!(tempo.grid(192000, frames, || false).unwrap().samples().len(), MAX_BEATS);
        assert_eq!(tempo.grid(192000, frames + 1, || false), Err(CueError::Timing));
        let mut analyzer = Beats::default().start(8000).unwrap();
        assert_eq!(analyzer.push(&[0.0], || true), Err(CueError::Cancelled));
        assert_eq!(analyzer.finish(|| false), Err(CueError::Cancelled));
        let a = analyze(&[0, 4000, 8000, 12000, 16000, 20000], 256);
        let mut calls = 0;
        assert_eq!(
            Beats::default().estimate(&a.attacks, a.frames, || {
                calls += 1;
                calls == 3
            }),
            Err(CueError::Cancelled)
        );
    }
}
