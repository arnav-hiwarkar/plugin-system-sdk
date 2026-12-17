//! Connected reveal over an immutable, host-approved alpha plane.
use serde::{Deserialize, Deserializer, Serialize, de};
use std::fmt;

pub const MAX_PIXELS: usize = 16 * 1024 * 1024;
pub const MAX_SEEDS: usize = 64;
const UNREACHED: u32 = u32::MAX;
const BLOCK: usize = 4096;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Settings")]
pub struct Reveal {
    /// Normalized [x, y] positions from the upper left.
    pub seeds: Vec<[f32; 2]>,
    /// Positive alpha at or above this value can carry the reveal.
    pub threshold: f32,
    /// Width of the smooth front as a fraction of the longest path.
    pub feather: f32,
    /// Normalized event onset and completion.
    pub start: f32,
    pub end: f32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    #[serde(deserialize_with = "read_seeds")]
    seeds: Vec<[f32; 2]>,
    threshold: f32,
    feather: f32,
    start: f32,
    end: f32,
}

impl TryFrom<Settings> for Reveal {
    type Error = &'static str;
    fn try_from(settings: Settings) -> Result<Self, Self::Error> {
        let Settings { seeds, threshold, feather, start, end } = settings;
        let reveal = Self { seeds, threshold, feather, start, end };
        reveal.validate()?;
        Ok(reveal)
    }
}

impl Default for Reveal {
    fn default() -> Self {
        Self { seeds: vec![[0.5, 0.5]], threshold: 0.0, feather: 0.1, start: 0.0, end: 1.0 }
    }
}

fn read_seeds<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<[f32; 2]>, D::Error> {
    struct Seeds;
    impl<'de> de::Visitor<'de> for Seeds {
        type Value = Vec<[f32; 2]>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(f, "one to {MAX_SEEDS} normalized seed pairs")
        }
        fn visit_seq<A: de::SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut seeds = buffer(MAX_SEEDS).map_err(de::Error::custom)?;
            while let Some(seed) = seq.next_element::<[f32; 2]>()? {
                if seeds.len() == MAX_SEEDS || !seed.into_iter().all(unit) {
                    return Err(de::Error::custom("Invalid reveal seed list."));
                }
                seeds.push(seed);
            }
            if seeds.is_empty() {
                return Err(de::Error::custom("Add a reveal seed."));
            }
            Ok(seeds)
        }
    }
    deserializer.deserialize_seq(Seeds)
}

fn unit(value: f32) -> bool {
    (0.0..=1.0).contains(&value)
}
fn buffer<T>(len: usize) -> Result<Vec<T>, &'static str> {
    let mut v = Vec::new();
    v.try_reserve_exact(len).map_err(|_| "Insufficient memory for reveal.")?;
    Ok(v)
}
fn check(cancelled: &mut impl FnMut() -> bool) -> Result<(), &'static str> {
    if cancelled() { Err("Reveal cancelled.") } else { Ok(()) }
}

/// Distances from the nearest seed, tied to the approved plane for this edit.
#[derive(Debug)]
pub struct Plan<'a> {
    alpha: &'a [f32],
    distance: Vec<u32>,
    longest: u32,
    start: f32,
    end: f32,
    feather: f32,
}

impl Reveal {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !(1..=MAX_SEEDS).contains(&self.seeds.len()) || !self.seeds.iter().flatten().copied().all(unit) {
            return Err("Choose one to 64 normalized reveal seeds.");
        }
        if ![self.threshold, self.feather, self.start, self.end].into_iter().all(unit) || self.start >= self.end {
            return Err("Use normalized reveal settings with start before end.");
        }
        Ok(())
    }

    /// Build once per frozen mask and settings. Seeds on blocked pixels fail the edit.
    pub fn plan<'a>(&self, width: u32, height: u32, alpha: &'a [f32], mut cancelled: impl FnMut() -> bool) -> Result<Plan<'a>, &'static str> {
        self.validate()?;
        let n = alpha.len();
        if n == 0 || n > MAX_PIXELS || u64::from(width) * u64::from(height) != n as u64 {
            return Err("Check reveal mask dimensions and pixel limit.");
        }
        check(&mut cancelled)?;
        let mut distance = buffer(n)?;
        for block in alpha.chunks(BLOCK) {
            if !block.iter().copied().all(unit) {
                return Err("Expected normalized mask alpha.");
            }
            distance.resize(distance.len() + block.len(), UNREACHED);
            check(&mut cancelled)?;
        }
        let passable = |i: usize| alpha[i] > 0.0 && alpha[i] >= self.threshold;
        let pixel = |v: f32, size: u32| (f64::from(v) * f64::from(size - 1)).round() as usize;
        let stride = width as usize;
        let mut queue = buffer::<u32>(n)?;
        for &[x, y] in &self.seeds {
            let i = pixel(y, height) * stride + pixel(x, width);
            if !passable(i) {
                return Err("Place each reveal seed inside the mask.");
            }
            if distance[i] == UNREACHED {
                distance[i] = 0;
                queue.push(i as u32);
            }
        }
        let mut head = 0usize;
        let mut longest = 0;
        while head < queue.len() {
            if head.is_multiple_of(BLOCK) {
                check(&mut cancelled)?;
            }
            let i = queue[head] as usize;
            head += 1;
            let next = distance[i] + 1;
            let mut visit = |j: usize| {
                if distance[j] == UNREACHED && passable(j) {
                    distance[j] = next;
                    longest = next;
                    queue.push(j as u32);
                }
            };
            let x = i % stride;
            if i >= stride {
                visit(i - stride);
            }
            if x > 0 {
                visit(i - 1);
            }
            if x + 1 < stride {
                visit(i + 1);
            }
            if i + stride < n {
                visit(i + stride);
            }
        }
        check(&mut cancelled)?;
        Ok(Plan { alpha, distance, longest, start: self.start, end: self.end, feather: self.feather })
    }

    /// One-shot final alpha. Do not multiply by the approved mask again.
    pub fn coverage(
        &self,
        width: u32,
        height: u32,
        alpha: &[f32],
        progress: f32,
        mut cancelled: impl FnMut() -> bool,
    ) -> Result<Vec<f32>, &'static str> {
        if !unit(progress) {
            return Err("Expected normalized reveal progress.");
        }
        self.plan(width, height, alpha, &mut cancelled)?.coverage(progress, cancelled)
    }
}

impl Plan<'_> {
    /// Four-neighbor steps at a row-major index, absent outside the reachable set.
    pub fn distance(&self, index: usize) -> Option<u32> {
        self.distance.get(index).copied().filter(|&d| d != UNREACHED)
    }

    /// Sample in any order. A cancelled frame leaves the plan reusable.
    pub fn coverage(&self, progress: f32, mut cancelled: impl FnMut() -> bool) -> Result<Vec<f32>, &'static str> {
        if !unit(progress) {
            return Err("Expected normalized reveal progress.");
        }
        check(&mut cancelled)?;
        let mut output = buffer(self.alpha.len())?;
        let time = (f64::from(progress) - f64::from(self.start)) / (f64::from(self.end) - f64::from(self.start));
        let width = f64::from(self.longest.max(1)) * f64::from(self.feather);
        let front = time * (f64::from(self.longest) + width);
        for (samples, steps) in self.alpha.chunks(BLOCK).zip(self.distance.chunks(BLOCK)) {
            for (&alpha, &d) in samples.iter().zip(steps) {
                let delta = front - f64::from(d);
                let value = if d == UNREACHED || progress <= self.start || delta < 0.0 {
                    0.0
                } else if progress >= self.end || delta >= width {
                    alpha
                } else {
                    let t = delta / width;
                    alpha * (t * t * (3.0 - 2.0 * t)) as f32
                };
                output.push(value);
            }
            check(&mut cancelled)?;
        }
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn left() -> Reveal {
        Reveal { seeds: vec![[0.0, 0.0]], feather: 0.0, ..Reveal::default() }
    }

    #[test]
    fn follows_detour_and_never_crosses_a_corner_or_row_boundary() {
        let mask = [1., 0., 1., 0., 1., 1., 0., 1., 0., 0., 1., 1., 1., 0., 0., 0., 0., 0., 1., 1.];
        let plan = left().plan(5, 4, &mask, || false).unwrap();
        assert!(plan.distance(2).unwrap() > plan.distance(12).unwrap());
        let half = plan.coverage(0.5, || false).unwrap();
        assert!(half[11] > half[2]);
        let full = plan.coverage(1.0, || false).unwrap();
        assert_eq!(full[2], mask[2]);
        for i in [1, 4, 18, 19] {
            assert_eq!(plan.distance(i), None);
            assert_eq!(full[i], 0.0);
        }
    }

    #[test]
    fn nearest_seed_wins_even_when_seed_order_changes() {
        let mut recipe = left();
        let mask = [1.0; 9];
        let single = recipe.plan(9, 1, &mask, || false).unwrap();
        recipe.seeds.extend([[1., 0.], [1., 0.]]);
        let both = recipe.plan(9, 1, &mask, || false).unwrap();
        assert!(both.distance(7).unwrap() < single.distance(7).unwrap());
        assert_eq!(both.distance(1), both.distance(7));
        recipe.seeds.reverse();
        let frame = recipe.coverage(9, 1, &mask, 0.5, || false).unwrap();
        assert_eq!(frame, both.coverage(0.5, || false).unwrap());
        assert!(frame[7] > frame[4]);
    }

    #[test]
    fn a_second_seed_enables_only_its_own_island() {
        let mask = [1., 1., 0., 1., 0., 1., 1., 1.];
        let mut recipe = left();
        let before = recipe.coverage(8, 1, &mask, 1., || false).unwrap();
        recipe.seeds.push([1., 0.]);
        let after = recipe.coverage(8, 1, &mask, 1., || false).unwrap();
        assert_eq!(before[..5], after[..5]);
        assert_eq!(after[3], 0.);
        assert!(before[5] < after[5]);
        assert_eq!(after[5..], mask[5..]);
    }

    #[test]
    fn soft_front_stays_inside_event_and_preserves_partial_alpha() {
        let recipe = Reveal { start: 0.25, end: 0.75, feather: 1.0, threshold: 0.5, ..left() };
        let mask = [0.5, 0.75, 1.0, 0.49, 1.0];
        let plan = recipe.plan(5, 1, &mask, || false).unwrap();
        let early = plan.coverage(0.375, || false).unwrap();
        let late = plan.coverage(0.625, || false).unwrap();
        assert!(early[0] > 0.0 && early[0] < mask[0]);
        assert!(late[2] > 0.0 && late[2] < mask[2]);
        assert!(early.iter().zip(&late).all(|(a, b)| a <= b));
        assert_eq!(plan.coverage(recipe.start, || false).unwrap(), [0.; 5]);
        assert_eq!(plan.coverage(recipe.end, || false).unwrap(), [0.5, 0.75, 1.0, 0., 0.]);
        assert_eq!(plan.coverage(0.375, || false).unwrap(), early);
    }

    #[test]
    fn isolated_seed_fades_and_hard_edge_opens_after_start() {
        let mask = [0.75];
        let soft = Reveal::default().coverage(1, 1, &mask, 0.5, || false).unwrap();
        let hard = left().coverage(1, 1, &mask, 0.5, || false).unwrap();
        assert!(soft[0] > 0.0 && soft[0] < hard[0]);
        assert_eq!(hard, mask);
        assert_eq!(left().coverage(1, 1, &mask, 0.0, || false).unwrap(), [0.]);
    }

    #[test]
    fn rejects_invalid_geometry_samples_seeds_and_times() {
        let r = left();
        assert!(r.plan(0, 1, &[], || false).is_err());
        assert!(r.plan(u32::MAX, u32::MAX, &[1.], || false).is_err());
        assert!(r.plan(2, 1, &[1., f32::NAN], || false).is_err());
        assert!(r.plan(2, 1, &[0., 1.], || false).is_err());
        assert!(r.coverage(1, 1, &[1.], f32::INFINITY, || false).is_err());
        for seeds in [vec![], vec![[0., 0.]; MAX_SEEDS + 1], vec![[0., -0.1]]] {
            assert!(Reveal { seeds, ..left() }.validate().is_err());
        }
        assert!(Reveal { end: 0., ..left() }.validate().is_err());
        assert!(Reveal { feather: f32::NAN, ..left() }.validate().is_err());
        assert!(Reveal { threshold: 1.1, ..left() }.validate().is_err());
    }

    #[test]
    fn cancellation_stops_at_each_checkpoint_without_publishing_a_partial_frame() {
        let mask = vec![1.; BLOCK + 1];
        let render = |stop: usize| {
            let mut polls = 0;
            let output = left().coverage(mask.len() as u32, 1, &mask, 1., || {
                polls += 1;
                polls == stop
            });
            (polls, output)
        };
        let (total, complete) = render(usize::MAX);
        assert_eq!(complete.unwrap(), mask);
        for stop in 1..=total {
            let (polls, result) = render(stop);
            assert_eq!(polls, stop);
            assert!(result.is_err());
        }
    }
}
