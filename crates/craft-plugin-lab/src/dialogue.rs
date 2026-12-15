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
#[derive(Default)]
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
        for (total, (l, r)) in out.values.iter_mut().zip(left.chunks_exact(WINDOW).zip(right.chunks_exact(WINDOW))) {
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

/// Version 1 weights see just two normalized RMS values and the current fraction of the job.
/// Output is two energy multipliers and a switch gate. It cannot add a cut or override shot limits.
pub struct Weights<'a>(craft_field::Kernel<'a>);

impl<'a> Weights<'a> {
    pub fn prepare(field: &'a craft_field::Field) -> Result<Self, &'static str> {
        field.prepare(10, 1).map(Self)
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
        for (l, r) in left.chunks_exact(WINDOW).zip(right.chunks_exact(WINDOW)) {
            self.vote(energy(l), energy(r));
        }
        Ok(())
    }

    /// Push a matched pair. Refusal does not advance either camera.
    pub fn push_levels(&mut self, pair: [Levels; 2]) -> Result<(), Refusal> {
        self.push_weighted(pair, None)
    }

    pub fn push_weighted(&mut self, [left, right]: [Levels; 2], weights: Option<&mut Weights<'_>>) -> Result<(), Refusal> {
        if left.len != right.len {
            return Err(Refusal::Sync);
        }
        if left.len == 0 || left.len > self.windows - self.seen {
            return Err(Refusal::Duration);
        }
        if let Some(weights) = weights {
            let rms = |e: i64| ((e as f64 / WINDOW as f64).sqrt() / 32768.0) as f32;
            let mut row = [[0.0; 3]; 10];
            for (i, p) in row.iter_mut().take(left.len).enumerate() {
                *p = [rms(left.values[i]), rms(right.values[i]), (self.seen + i) as f32 / (self.windows - 1) as f32];
            }
            weights.0.row(0, &mut row).map_err(|_| Refusal::Controls)?;
            for (i, [a, b, gate]) in row.into_iter().take(left.len).enumerate() {
                let scale = |e: i64, w: f32| if gate >= 0.5 { (e as f64 * f64::from(w)).round() as i64 } else { 0 };
                self.vote(scale(left.values[i], a), scale(right.values[i], b));
            }
        } else {
            for i in 0..left.len {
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
