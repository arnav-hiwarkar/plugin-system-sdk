pub const WINDOW: usize = 4800;
const HOLD: usize = 5;
const CONFIRM: usize = 3;

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    Duration,
    Sync,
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
    seen: usize,
    start: usize,
    streak: usize,
    angle: Angle,
    video: Vec<Cut>,
}

impl Detector {
    /// Declare the full duration so the last shot can observe the minimum hold.
    pub fn new(samples: usize) -> Result<Self, Refusal> {
        if !(WINDOW * HOLD..=WINDOW * 6000).contains(&samples) || !samples.is_multiple_of(WINDOW) {
            return Err(Refusal::Duration);
        }
        Ok(Self { windows: samples / WINDOW, seen: 0, start: 0, streak: 0, angle: Angle::Left, video: vec![Cut { sample: 0, angle: Angle::Left }] })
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
            if other < WINDOW as i64 * 512 * 512 || other * 2 <= current * 3 {
                self.streak = 0;
                continue;
            }
            self.streak += 1;
            if self.streak >= CONFIRM && self.seen - self.start >= HOLD && self.seen + HOLD <= self.windows {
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
