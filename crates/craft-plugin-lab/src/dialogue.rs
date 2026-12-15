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
    if !(WINDOW * HOLD..=WINDOW * 6000).contains(&master.len()) || !master.len().is_multiple_of(WINDOW) {
        return Err(Refusal::Duration);
    }
    let mut angle = Angle::Left;
    let mut video = vec![Cut { sample: 0, angle }];
    let mut start = 0;
    let mut streak = 0;
    for (i, (l, r)) in left.chunks_exact(WINDOW).zip(right.chunks_exact(WINDOW)).enumerate() {
        let (a, b) = (energy(l), energy(r));
        let (current, other) = if angle == Angle::Left { (a, b) } else { (b, a) };
        if other < WINDOW as i64 * 512 * 512 || other * 2 <= current * 3 {
            streak = 0;
            continue;
        }
        streak += 1;
        let boundary = i + 1;
        if streak >= CONFIRM && boundary - start >= HOLD && boundary + HOLD <= master.len() / WINDOW {
            angle = match angle {
                Angle::Left => Angle::Right,
                Angle::Right => Angle::Left,
            };
            video.push(Cut { sample: boundary * WINDOW, angle });
            start = boundary;
            streak = 0;
        }
    }
    Ok(Proposal { video, master })
}
