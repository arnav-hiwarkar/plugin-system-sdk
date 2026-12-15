pub const WINDOW: usize = 4800;
const HOLD: usize = 5;
const CONFIRM: usize = 3;

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    Duration,
    Sync,
    Controls,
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
            self.seen += 1;
            let (a, b) = (energy(l), energy(r));
            let (current, other) = if self.angle == Angle::Left { (a, b) } else { (b, a) };
            if other < WINDOW as i64 * 512 * 512 || other as f64 <= current as f64 * self.ratio {
                self.streak = 0;
                continue;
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
        Ok(())
    }

    /// Reject early termination so a partial proposal cannot be applied.
    pub fn finish(self) -> Result<Vec<Cut>, Refusal> {
        if self.seen != self.windows {
            return Err(Refusal::Duration);
        }
        Ok(self.video)
    }
}
