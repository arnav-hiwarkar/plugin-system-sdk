mod volume;
pub use volume::{Analysis, Automation, VolumeKey};
pub const WINDOW: usize = 4800;
const HOLD: usize = 5;
const CONFIRM: usize = 3;

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    Duration,
    Sync,
    Controls,
    InvalidSample,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Angle {
    Left,
    Right,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Cut {
    pub sample: usize,
    pub angle: Angle,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Proposal<'a> {
    pub video: Vec<Cut>,
    pub master: &'a [i16],
}

fn energy(samples: &[i16]) -> i64 {
    samples.iter().map(|&s| i64::from(s).pow(2)).sum()
}

pub fn propose<'a>(left: &[i16], right: &[i16], master: &'a [i16]) -> Result<Proposal<'a>, Refusal> {
    if left.len() != master.len() || right.len() != master.len() {
        return Err(Refusal::Sync);
    }
    let mut detector = Detector::new(master.len())?;
    detector.push(left, right)?;
    Ok(Proposal { video: detector.finish()?, master })
}

/// Up to one second of 48 kHz mono or stereo, reduced to window energies before the next camera is read.
/// A mono source passes the same slice twice. No decoded audio is retained.
#[derive(Clone, Copy, Default)]
pub struct Levels {
    values: [i64; 10],
    len: usize,
}

impl Levels {
    pub fn read([left, right]: [&[f32]; 2], frames: usize) -> Result<Self, Refusal> {
        if left.len() != frames || right.len() != frames {
            return Err(Refusal::Sync);
        }
        if frames == 0 || frames > 10 * WINDOW || !frames.is_multiple_of(WINDOW) {
            return Err(Refusal::Duration);
        }
        let mut out = Self { len: frames / WINDOW, ..Default::default() };
        for (total, (l, r)) in out.values.iter_mut().zip(left.as_chunks::<WINDOW>().0.iter().zip(right.as_chunks::<WINDOW>().0)) {
            let mut sum = 0;
            for (&a, &b) in l.iter().zip(r) {
                let mono = (a + b) * 0.5;
                if !mono.is_finite() {
                    return Err(Refusal::InvalidSample);
                }
                sum += i64::from((mono * 32768.0).round() as i16).pow(2);
            }
            *total = sum;
        }
        Ok(out)
    }
}

fn rms(e: i64) -> f32 {
    ((e as f64 / WINDOW as f64).sqrt() / 32768.0) as f32
}

/// Which microphones cleared a floor and remained close enough in level to count as overlap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegionKind {
    Quiet,
    Left,
    Right,
    Both,
}

/// Half-open offsets in 48 kHz samples relative to the first measured frame.
/// Peak is the maximum of the two window RMS levels in dBFS, floored at -120 dBFS.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region {
    pub start: usize,
    pub end: usize,
    pub kind: RegionKind,
    pub peak_db: f32,
}

/// Two microphone energies per 100 ms. At most 600 one-second blocks, with no retained PCM.
pub struct Tracks {
    windows: usize,
    seen: usize,
    blocks: Vec<[Levels; 2]>,
}

impl Tracks {
    pub fn new(samples: usize) -> Result<Self, &'static str> {
        if !(WINDOW * 5..=WINDOW * 6000).contains(&samples) || !samples.is_multiple_of(WINDOW) {
            return Err("Measure from 0.5 to 600 seconds in whole 100 ms windows.");
        }
        let windows = samples / WINDOW;
        Ok(Self { windows, seen: 0, blocks: Vec::with_capacity(windows.div_ceil(10)) })
    }

    /// Append one second or the exact remaining tail, without retaining a reference to media.
    pub fn append(&mut self, pair: [Levels; 2]) -> Result<(), &'static str> {
        let expected = (self.windows - self.seen).min(10);
        if expected == 0 || pair.iter().any(|p| p.len != expected) {
            return Err("Supply synchronized one-second microphone blocks and one final remainder.");
        }
        self.blocks.push(pair);
        self.seen += expected;
        Ok(())
    }

    /// Interleaved signed 16-bit little-endian stereo with one 48 kHz microphone per channel.
    pub fn append_pcm16(&mut self, data: &[u8]) -> Result<(), &'static str> {
        let windows = (self.windows - self.seen).min(10);
        if windows == 0 || data.len() != windows * WINDOW * 4 {
            return Err("Expected one complete pair of microphone blocks.");
        }
        let mut pair = [Levels { len: windows, ..Levels::default() }; 2];
        for (i, window) in data.as_chunks::<{ WINDOW * 4 }>().0.iter().enumerate() {
            for &[a, b, c, d] in window.as_chunks::<4>().0 {
                pair[0].values[i] += i64::from(i16::from_le_bytes([a, b])).pow(2);
                pair[1].values[i] += i64::from(i16::from_le_bytes([c, d])).pow(2);
            }
        }
        self.append(pair)
    }

    /// Unweighted RMS for the two preview lanes. Use the measured energies for all detector decisions.
    pub fn levels(&self) -> impl Iterator<Item = [f32; 2]> + '_ {
        self.blocks.iter().flat_map(|[a, b]| (0..a.len).map(move |i| [rms(a.values[i]), rms(b.values[i])]))
    }

    /// Coalesce consecutive equivalent windows. Omit short runs without merging across the gap.
    pub fn regions(&self, floor_db: f32, overlap_db: f32, min_windows: usize, cancelled: impl Fn() -> bool) -> Result<Vec<Region>, &'static str> {
        if self.seen != self.windows {
            return Err("Measure both microphones through the last window first.");
        }
        if !(-90.0..=-6.0).contains(&floor_db) || !(0.0..=24.0).contains(&overlap_db) || !(1..=100).contains(&min_windows) {
            return Err("Choose a floor from -90 to -6 dBFS, overlap from 0 to 24 dB and 1–100 windows.");
        }
        let floor = 10.0f32.powf(floor_db / 20.0);
        let ratio = 10.0f32.powf(-overlap_db / 20.0);
        let mut regions = Vec::with_capacity((self.windows / min_windows).min(128));
        let mut run: Option<Region> = None;
        let mut peak = 0.0f32;
        let mut emit = |mut r: Region, p: f32| {
            if r.end - r.start >= min_windows * WINDOW {
                r.peak_db = 20.0 * p.max(0.000001).log10();
                regions.push(r);
            }
        };
        for (i, [a, b]) in self.levels().enumerate() {
            if i % 10 == 0 && cancelled() {
                return Err("Microphone analysis cancelled.");
            }
            let high = a.max(b);
            let low = a.min(b);
            let kind = if high < floor {
                RegionKind::Quiet
            } else if low >= floor && low >= high * ratio {
                RegionKind::Both
            } else if a > b {
                RegionKind::Left
            } else {
                RegionKind::Right
            };
            if run.as_ref().is_some_and(|r| r.kind != kind) {
                if let Some(r) = run.take() {
                    emit(r, peak);
                }
                peak = 0.0;
            }
            let active = run.get_or_insert(Region { start: i * WINDOW, end: 0, kind, peak_db: 0.0 });
            active.end = (i + 1) * WINDOW;
            peak = peak.max(high);
        }
        if cancelled() {
            return Err("Microphone analysis cancelled.");
        }
        if let Some(r) = run {
            emit(r, peak);
        }
        Ok(regions)
    }

    pub fn detect(
        &self,
        hold: usize,
        confirm: usize,
        margin_db: f32,
        field: Option<&craft_field::Field>,
        cancelled: impl Fn() -> bool,
    ) -> Result<Vec<Cut>, &'static str> {
        Ok(self.analyze(hold, confirm, margin_db, field, false, cancelled)?.cuts)
    }

    /// Retain the second and third outputs only for a separately authorized audio proposal.
    pub fn analyze(
        &self,
        hold: usize,
        confirm: usize,
        margin_db: f32,
        field: Option<&craft_field::Field>,
        capture_volume: bool,
        cancelled: impl Fn() -> bool,
    ) -> Result<Analysis, &'static str> {
        self.analyze_inner([hold, confirm], margin_db, field, capture_volume, None, cancelled)
    }

    /// Save up to 6,000 weighted energy pairs for one reviewed input and set of package controls.
    pub fn analyze_for_review(
        &self,
        hold: usize,
        confirm: usize,
        margin_db: f32,
        field: Option<&craft_field::Field>,
        capture_volume: bool,
        cancelled: impl Fn() -> bool,
    ) -> Result<(Analysis, Votes), &'static str> {
        let mut votes = Votes(Vec::with_capacity(self.windows));
        let analysis = self.analyze_inner([hold, confirm], margin_db, field, capture_volume, Some(&mut votes), cancelled)?;
        Ok((analysis, votes))
    }

    fn analyze_inner(
        &self,
        [hold, confirm]: [usize; 2],
        margin_db: f32,
        field: Option<&craft_field::Field>,
        capture_volume: bool,
        mut save: Option<&mut Votes>,
        cancelled: impl Fn() -> bool,
    ) -> Result<Analysis, &'static str> {
        if self.seen != self.windows {
            return Err("Measure both microphones through the last window first.");
        }
        let mut detector = Detector::configured(self.windows * WINDOW, hold, confirm, margin_db)
            .map_err(|_| "Check the margin and confirmation time. The minimum shot must fit the overlap.")?;
        if let Some(f) = field {
            f.admit(self.windows, 1)?;
        }
        let mut weights = match field {
            Some(f) if !capture_volume && f.has_outputs() => Some(Weights { program: Rule::Camera(f.prepare_primary(10)?), automation: None }),
            Some(f) => Some(Weights::prepare(f)?),
            None => None,
        };
        if capture_volume && let Some(Weights { program: Rule::WithVolume(_), automation }) = &mut weights {
            *automation = Some(Automation::new(self.windows));
        }
        for &block in &self.blocks {
            if cancelled() {
                return Err("Analysis cancelled.");
            }
            detector.push_recorded(block, weights.as_mut(), save.as_deref_mut()).map_err(|_| "Cannot apply this rule to the microphone levels.")?;
        }
        if cancelled() {
            return Err("Analysis cancelled.");
        }
        let cuts = detector.finish().map_err(|_| "Analysis ended before the final window.")?;
        Ok(Analysis { cuts, automation: weights.and_then(|w| w.automation) })
    }
}

/// Bounded camera input after applying the package, without decoded microphone samples.
pub struct Votes(Vec<[i64; 2]>);

impl Votes {
    /// Recalculate native shot boundaries without evaluating the package or regenerating Volume cues.
    pub fn retune(&self, hold: usize, confirm: usize, margin_db: f32, cancelled: impl Fn() -> bool) -> Result<Vec<Cut>, &'static str> {
        let mut detector = Detector::configured(self.0.len() * WINDOW, hold, confirm, margin_db)
            .map_err(|_| "Check the margin and confirmation time. The minimum shot must fit the overlap.")?;
        for block in self.0.chunks(64) {
            if cancelled() {
                return Err("Analysis cancelled.");
            }
            for &[a, b] in block {
                detector.vote(a, b);
            }
        }
        if cancelled() {
            return Err("Analysis cancelled.");
        }
        detector.finish().map_err(|_| "Analysis ended before the final window.")
    }
}

/// Camera weights see two normalized RMS values and progress. Extra outputs may shape an optional volume proposal.
/// A rule cannot override the shot limits or grant audio access.
pub struct Weights<'a> {
    program: Rule<'a>,
    automation: Option<Automation>,
}

enum Rule<'a> {
    Camera(craft_field::Kernel<'a>),
    WithVolume(craft_field::SeriesKernel<'a>),
}

impl<'a> Weights<'a> {
    pub fn prepare(field: &'a craft_field::Field) -> Result<Self, &'static str> {
        let program = if field.has_outputs() { Rule::WithVolume(field.prepare_series(10)?) } else { Rule::Camera(field.prepare(10, 1)?) };
        Ok(Self { program, automation: None })
    }
}

/// Incremental 48 kHz camera switching. No master audio or session access is needed.
pub struct Detector {
    windows: usize,
    hold: usize,
    confirm: usize,
    ratio: f64,
    seen: usize,
    start: usize,
    streak: usize,
    angle: Angle,
    video: Vec<Cut>,
}

impl Detector {
    /// Declare the full duration so the last shot can observe the minimum hold.
    pub fn new(samples: usize) -> Result<Self, Refusal> {
        Self::configured(samples, HOLD, CONFIRM, 1.7609125)
    }

    /// Window lengths are 100 ms. The margin compares the energy of the two microphones in decibels.
    pub fn configured(samples: usize, hold_windows: usize, confirm_windows: usize, margin_db: f32) -> Result<Self, Refusal> {
        if !(5..=100).contains(&hold_windows) || !(1..=hold_windows).contains(&confirm_windows) || !(0.0..=24.0).contains(&margin_db) {
            return Err(Refusal::Controls);
        }
        if !(WINDOW * hold_windows..=WINDOW * 6000).contains(&samples) || !samples.is_multiple_of(WINDOW) {
            return Err(Refusal::Duration);
        }
        let ratio = if margin_db == 1.7609125 { 1.5 } else { 10.0_f64.powf(f64::from(margin_db) / 10.0) };
        Ok(Self {
            hold: hold_windows,
            confirm: confirm_windows,
            ratio,
            windows: samples / WINDOW,
            seen: 0,
            start: 0,
            streak: 0,
            angle: Angle::Left,
            video: vec![Cut { sample: 0, angle: Angle::Left }],
        })
    }

    /// Supply equal, contiguous blocks of whole 100 ms windows from both microphones.
    pub fn push(&mut self, left: &[i16], right: &[i16]) -> Result<(), Refusal> {
        if left.len() != right.len() {
            return Err(Refusal::Sync);
        }
        if !left.len().is_multiple_of(WINDOW) || left.len() / WINDOW > self.windows - self.seen {
            return Err(Refusal::Duration);
        }
        for (l, r) in left.as_chunks::<WINDOW>().0.iter().zip(right.as_chunks::<WINDOW>().0) {
            self.vote(energy(l), energy(r));
        }
        Ok(())
    }

    /// Push a matched pair. Refusal does not advance either camera.
    pub fn push_levels(&mut self, pair: [Levels; 2]) -> Result<(), Refusal> {
        self.push_weighted(pair, None)
    }

    pub fn push_weighted(&mut self, pair: [Levels; 2], weights: Option<&mut Weights<'_>>) -> Result<(), Refusal> {
        self.push_recorded(pair, weights, None)
    }
    fn push_recorded(
        &mut self,
        [left, right]: [Levels; 2],
        weights: Option<&mut Weights<'_>>,
        mut record: Option<&mut Votes>,
    ) -> Result<(), Refusal> {
        if left.len != right.len {
            return Err(Refusal::Sync);
        }
        if left.len == 0 || left.len > self.windows - self.seen {
            return Err(Refusal::Duration);
        }
        if let Some(weights) = weights {
            let mut row = [[0.0; 3]; 10];
            for (i, p) in row.iter_mut().take(left.len).enumerate() {
                *p = [rms(left.values[i]), rms(right.values[i]), (self.seen + i) as f32 / (self.windows - 1) as f32];
            }
            match &mut weights.program {
                Rule::Camera(kernel) => kernel.row(0, &mut row).map_err(|_| Refusal::Controls)?,
                Rule::WithVolume(kernel) => {
                    let levels = row;
                    let mut extra = [craft_field::Appearance { tint: [0.0; 3], shape: [0.0; 3] }; 10];
                    kernel.evaluate(&mut row, &mut extra).map_err(|_| Refusal::Controls)?;
                    if let Some(automation) = &mut weights.automation {
                        for ([a, b, _], out) in levels.into_iter().zip(extra).take(left.len) {
                            automation.push([a, b], out.tint, out.shape);
                        }
                    }
                }
            }
            for (i, [a, b, gate]) in row.into_iter().take(left.len).enumerate() {
                let scale = |e: i64, w: f32| if gate >= 0.5 { (e as f64 * f64::from(w)).round() as i64 } else { 0 };
                let vote = [scale(left.values[i], a), scale(right.values[i], b)];
                if let Some(cache) = &mut record {
                    cache.0.push(vote);
                }
                self.vote(vote[0], vote[1]);
            }
        } else {
            for i in 0..left.len {
                if let Some(cache) = &mut record {
                    cache.0.push([left.values[i], right.values[i]]);
                }
                self.vote(left.values[i], right.values[i]);
            }
        }
        Ok(())
    }

    fn vote(&mut self, a: i64, b: i64) {
        self.seen += 1;
        let (current, other) = if self.angle == Angle::Left { (a, b) } else { (b, a) };
        if other < WINDOW as i64 * 512 * 512 || other as f64 <= current as f64 * self.ratio {
            self.streak = 0;
            return;
        }
        self.streak += 1;
        if self.streak >= self.confirm && self.seen - self.start >= self.hold && self.seen + self.hold <= self.windows {
            self.angle = match self.angle {
                Angle::Left => Angle::Right,
                Angle::Right => Angle::Left,
            };
            self.video.push(Cut { sample: self.seen * WINDOW, angle: self.angle });
            self.start = self.seen;
            self.streak = 0;
        }
    }

    /// Reject early termination so a partial proposal cannot be applied.
    pub fn finish(self) -> Result<Vec<Cut>, Refusal> {
        if self.seen != self.windows {
            return Err(Refusal::Duration);
        }
        Ok(self.video)
    }
}
