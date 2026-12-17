//! Finite, random-access 2D particle animation over a frozen source.
use crate::drift::Drift;
use serde::{Deserialize, Serialize};

pub const HZ: u32 = 120;
pub const MAX_TICKS: u32 = 8 * HZ;
pub const MAX_PIXELS: usize = 4 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Emitter {
    pub seed: u32,
    pub geometry: Geometry,
    pub burst: u32,
    pub rate: u32,
    pub duration: u32,
    pub lifetime: u32,
    pub velocity: [f32; 2],
    pub jitter: [f32; 2],
    pub acceleration: [f32; 2],
    pub drag: f32,
    pub radius: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Geometry {
    Point { at: [f32; 2] },
    Line { from: [f32; 2], to: [f32; 2] },
    Mask,
}

impl Default for Emitter {
    fn default() -> Self {
        Self {
            seed: 41,
            geometry: Geometry::Line { from: [0.25, 0.8], to: [0.75, 0.8] },
            burst: 8,
            rate: 48,
            duration: 240,
            lifetime: 180,
            velocity: [0., -0.65],
            jitter: [0.18, 0.1],
            acceleration: [0.08, 0.6],
            drag: 0.4,
            radius: 3.5,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Mask<'a> {
    pub width: usize,
    pub height: usize,
    pub alpha: &'a [u8],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Death,
    Birth,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Event {
    pub tick: u32,
    pub kind: Kind,
    pub id: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub id: u32,
    pub position: [f32; 2],
    pub radius: f32,
    pub opacity: f32,
}

#[derive(Clone, Debug)]
struct Spawn {
    tick: u32,
    origin: [f32; 2],
    velocity: [f32; 2],
}

#[derive(Clone, Debug)]
pub struct Plan {
    settings: Emitter,
    births: Vec<Spawn>,
    events: Vec<Event>,
    end: u32,
}

fn check(cancelled: &dyn Fn() -> bool) -> Result<(), &'static str> {
    if cancelled() { Err("Emitter cancelled.") } else { Ok(()) }
}

// Counter-based sampling keeps position and the two velocity lanes independent.
fn sample(seed: u32, id: u32, lane: u32) -> u32 {
    let mut x = seed.wrapping_add((id * 3 + lane + 1).wrapping_mul(0x9e37_79b9));
    x = (x ^ (x >> 16)).wrapping_mul(0x85eb_ca6b);
    x = (x ^ (x >> 13)).wrapping_mul(0xc2b2_ae35);
    x ^ (x >> 16)
}

fn unit(word: u32) -> f32 {
    (word >> 8) as f32 / 16_777_216.
}

struct Coverage {
    width: usize,
    height: usize,
    cumulative: Vec<u32>,
    total: u32,
}

impl Coverage {
    fn read(mask: Mask<'_>, cancelled: &dyn Fn() -> bool) -> Result<Self, &'static str> {
        if !(1..=8192).contains(&mask.width)
            || !(1..=8192).contains(&mask.height)
            || mask.alpha.len() > MAX_PIXELS
            || mask.alpha.len() != mask.width * mask.height
        {
            return Err("Use a complete mask up to 8192 per side and 4,194,304 pixels.");
        }
        // MAX_PIXELS * 255 fits in u32.
        let mut total = 0;
        let mut cumulative = Vec::with_capacity(mask.alpha.len());
        for chunk in mask.alpha.chunks(1024) {
            check(cancelled)?;
            for &alpha in chunk {
                total += u32::from(alpha);
                cumulative.push(total);
            }
        }
        if total == 0 {
            return Err("Select a mask with visible coverage.");
        }
        Ok(Self { width: mask.width, height: mask.height, cumulative, total })
    }

    fn center(&self, word: u32) -> [f32; 2] {
        let target = ((u64::from(word) * u64::from(self.total)) >> 32) as u32;
        let index = self.cumulative.partition_point(|&sum| sum <= target);
        [((index % self.width) as f32 + 0.5) / self.width as f32, ((index / self.width) as f32 + 0.5) / self.height as f32]
    }
}

impl Emitter {
    pub fn validate(&self) -> Result<(), &'static str> {
        let inside = |point: [f32; 2]| point.into_iter().all(|x| (0.0..=1.0).contains(&x));
        match self.geometry {
            Geometry::Point { at } if !inside(at) => {
                return Err("Place the point inside the canvas.");
            }
            Geometry::Line { from, to } if !inside(from) || !inside(to) || from == to => {
                return Err("Choose two distinct points inside the canvas.");
            }
            _ => {}
        }
        if !(1..=MAX_TICKS).contains(&self.duration)
            || !(1..=MAX_TICKS).contains(&self.lifetime)
            || self.rate > Drift::LIMIT as u32
            || self.burst > Drift::LIMIT as u32
        {
            return Err("Use 1–960 ticks for duration and lifetime and at most 4096 for rate and burst.");
        }
        let count = self.count() as usize;
        if !(1..=Drift::LIMIT).contains(&count) || count * self.lifetime as usize > Drift::PARTICLE_SECONDS * HZ as usize {
            return Err("Use 1–4096 births and at most 16,384 particle seconds.");
        }
        if !self.velocity.iter().chain(&self.acceleration).all(|x| x.abs() <= 8.)
            || !self.jitter.iter().all(|x| (0.0..=8.0).contains(x))
            || !(0.0..=20.).contains(&self.drag)
            || !(0.25..=Drift::radius_limit(count)).contains(&self.radius)
        {
            return Err("Use velocity and acceleration within ±8, jitter 0–8, drag 0–20 and a radius within the particle budget.");
        }
        Ok(())
    }

    // Called only after the scalar limits are checked.
    fn count(&self) -> u32 {
        self.burst + (self.rate * self.duration).div_ceil(HZ)
    }

    pub fn prepare(&self, mask: Option<Mask<'_>>, cancelled: &dyn Fn() -> bool) -> Result<Plan, &'static str> {
        self.validate()?;
        check(cancelled)?;
        let coverage = match (self.geometry, mask) {
            (Geometry::Mask, Some(input)) => Some(Coverage::read(input, cancelled)?),
            (Geometry::Mask, None) => return Err("Choose an emitter mask."),
            (_, Some(_)) => return Err("Only mask emitters accept coverage."),
            (_, None) => None,
        };
        let count = self.count();
        let mut births = Vec::with_capacity(count as usize);
        let mut events = Vec::with_capacity(2 * count as usize);
        let mut end = 0;
        for id in 0..count {
            check(cancelled)?;
            // A zero rate has no ids beyond the burst.
            let tick = if id < self.burst { 0 } else { (id - self.burst) * HZ / self.rate };
            let word = sample(self.seed, id, 0);
            let origin = match self.geometry {
                Geometry::Point { at } => at,
                Geometry::Line { from, to } => std::array::from_fn(|i| from[i] + (to[i] - from[i]) * unit(word)),
                Geometry::Mask => coverage.as_ref().ok_or("Missing emitter mask.")?.center(word),
            };
            let velocity = std::array::from_fn(|i| self.velocity[i] + self.jitter[i] * (2. * unit(sample(self.seed, id, i as u32 + 1)) - 1.));
            births.push(Spawn { tick, origin, velocity });
            end = tick + self.lifetime;
            events.push(Event { tick, kind: Kind::Birth, id });
            events.push(Event { tick: end, kind: Kind::Death, id });
        }
        events.sort_unstable();
        check(cancelled)?;
        Ok(Plan { settings: self.clone(), births, events, end })
    }
}

impl Plan {
    pub fn events(&self) -> &[Event] {
        &self.events
    }
    pub fn end_tick(&self) -> u32 {
        self.end
    }

    /// Live poses in birth order. Each query is independent of all earlier queries.
    pub fn seek(&self, tick: u32, cancelled: &dyn Fn() -> bool) -> Result<Vec<Pose>, &'static str> {
        if tick > self.end {
            return Err("Seek within the emitter timeline.");
        }
        check(cancelled)?;
        let s = &self.settings;
        let first = self.births.partition_point(|b| b.tick + s.lifetime <= tick);
        let after = self.births.partition_point(|b| b.tick <= tick);
        let mut poses = Vec::with_capacity(after - first);
        for (id, b) in self.births.iter().enumerate().take(after).skip(first) {
            check(cancelled)?;
            let age = tick - b.tick;
            let t = f64::from(age) / f64::from(HZ);
            // Exact displacement for dv/dt = acceleration - drag * v.
            // Series near zero avoids cancellation in (t - travel) / drag.
            let drag = f64::from(s.drag);
            let x = drag * t;
            let (travel, fall) = if x < 1e-4 {
                (t * (1. - x / 2. + x * x / 6.), t * t * (0.5 - x / 6. + x * x / 24.))
            } else {
                let travel = -(-x).exp_m1() / drag;
                (travel, (t - travel) / drag)
            };
            let position =
                std::array::from_fn(|i| (f64::from(b.origin[i]) + f64::from(b.velocity[i]) * travel + f64::from(s.acceleration[i]) * fall) as f32);
            poses.push(Pose { id: id as u32, position, radius: s.radius, opacity: 1. - age as f32 / s.lifetime as f32 });
        }
        check(cancelled)?;
        Ok(poses)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn fractional_rate_window_and_simultaneous_events() {
        let s = Emitter { burst: 1, rate: 2, duration: HZ + 1, lifetime: HZ / 2, ..Emitter::default() };
        let plan = s.prepare(None, &|| false).unwrap();
        let events: Vec<_> = plan.events().iter().map(|e| (e.tick, e.kind, e.id)).collect();
        use Kind::{Birth, Death};
        assert_eq!(
            events,
            [(0, Birth, 0), (0, Birth, 1), (60, Death, 0), (60, Death, 1), (60, Birth, 2), (120, Death, 2), (120, Birth, 3), (180, Death, 3),]
        );
        let alive = plan.seek(60, &|| false).unwrap();
        assert_eq!(alive.len(), 1);
        assert_eq!(alive[0].id, 2);
        assert!(plan.seek(plan.end_tick(), &|| false).unwrap().is_empty());
        assert!(plan.seek(u32::MAX, &|| false).is_err());
    }

    #[test]
    fn replay_after_scrub_and_rebuild() {
        let mut s = Emitter::default();
        let plan = s.prepare(None, &|| false).unwrap();
        let later = plan.seek(HZ, &|| false).unwrap();
        let initial = plan.seek(0, &|| false).unwrap();
        assert!(initial.iter().all(|p| (0.25..=0.75).contains(&p.position[0]) && p.position[1] == 0.8));
        assert_eq!(later, plan.seek(HZ, &|| false).unwrap());
        let replay = s.prepare(None, &|| false).unwrap();
        assert_eq!(plan.events(), replay.events());
        assert_eq!(later, replay.seek(HZ, &|| false).unwrap());
        s.seed += 1;
        let changed = s.prepare(None, &|| false).unwrap();
        assert_ne!(initial, changed.seek(0, &|| false).unwrap());
    }

    #[test]
    fn ballistic_motion_drag_and_fade() {
        let mut s = Emitter {
            geometry: Geometry::Point { at: [0., 0.] },
            rate: 0,
            burst: 1,
            lifetime: HZ * 2,
            velocity: [1., 0.],
            jitter: [0.; 2],
            acceleration: [0., 2.],
            drag: 0.,
            ..Emitter::default()
        };
        let at_second = |s: &Emitter| s.prepare(None, &|| false).unwrap().seek(HZ, &|| false).unwrap()[0];
        let free = at_second(&s);
        assert_eq!(free.position, [1., 1.]);
        assert_eq!(free.opacity, 0.5);
        s.drag = f32::MIN_POSITIVE;
        assert_eq!(at_second(&s), free);
        s.drag = 1.;
        let damped = at_second(&s);
        assert!(damped.position.into_iter().all(|x| x > 0. && x < 1.));
    }

    #[test]
    fn coverage_weights_and_transparent_texels() {
        let mask = Mask { width: 2, height: 2, alpha: &[0, 1, 3, 0] };
        let c = Coverage::read(mask, &|| false).unwrap();
        assert_eq!(c.center(0), [0.75, 0.25]);
        assert_eq!(c.center((1 << 30) - 1), [0.75, 0.25]);
        assert_eq!(c.center(1 << 30), [0.25, 0.75]);
        assert_eq!(c.center(u32::MAX), [0.25, 0.75]);
        let mut s = Emitter::default();
        assert!(s.prepare(Some(mask), &|| false).is_err());
        s.geometry = Geometry::Mask;
        assert!(s.prepare(None, &|| false).is_err());
        for bad in [Mask { width: usize::MAX, ..mask }, Mask { alpha: &[0; 4], ..mask }, Mask { alpha: &[1], ..mask }] {
            assert!(s.prepare(Some(bad), &|| false).is_err());
        }
        let plan = s.prepare(Some(Mask { alpha: &[0, 0, 255, 0], ..mask }), &|| false).unwrap();
        assert!(plan.seek(0, &|| false).unwrap().iter().all(|p| p.position == [0.25, 0.75]));
    }

    #[test]
    fn stop_during_mask_or_seek_and_retry() {
        let s = Emitter { geometry: Geometry::Mask, ..Emitter::default() };
        let mask = Mask { width: 64, height: 64, alpha: &[1; 4096] };
        let polls = Cell::new(0);
        let stop = || {
            polls.set(polls.get() + 1);
            polls.get() >= 3
        };
        assert!(s.prepare(Some(mask), &stop).is_err());
        let plan = s.prepare(Some(mask), &|| false).unwrap();
        polls.set(0);
        assert!(plan.seek(0, &stop).is_err());
        assert!(!plan.seek(0, &|| false).unwrap().is_empty());
    }

    #[test]
    fn reject_bad_inputs_before_scheduling() {
        let s = Emitter::default();
        for bad in [
            Emitter { duration: u32::MAX, rate: u32::MAX, ..s.clone() },
            Emitter { burst: 0, rate: 0, ..s.clone() },
            Emitter { rate: 4096, duration: HZ, ..s.clone() },
            Emitter { burst: 4096, rate: 0, lifetime: MAX_TICKS, ..s.clone() },
            Emitter { burst: 4096, rate: 0, radius: 24., ..s.clone() },
            Emitter { geometry: Geometry::Point { at: [f32::NAN, 0.] }, ..s.clone() },
            Emitter { acceleration: [0., f32::INFINITY], ..s.clone() },
            Emitter { drag: f32::NAN, ..s.clone() },
        ] {
            assert!(bad.validate().is_err());
        }
    }
}
