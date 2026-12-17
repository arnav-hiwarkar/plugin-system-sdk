//! Two rigid 2D segments. Only the recipe crosses the author boundary.
//! Native IDs, rest transforms and animated controls stay in the host.
use serde::{Deserialize, Serialize};

pub type Point = [f64; 2];
pub const MAX_SAMPLES: usize = 4096;
pub const MAX_KEYS: usize = 4 * MAX_SAMPLES;
const LIMIT: f64 = 1_000_000.0;
const EPS: f64 = 1e-8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Bend {
    /// Follow the pole, starting on the rest side when ambiguous.
    Pole,
    /// Positive cross product of the aim and the upper arm (screen coordinates).
    Clockwise,
    Counterclockwise,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rig {
    pub version: u8,
    pub bend: Bend,
    /// Composition pixels, added to the native target.
    pub target_offset: Point,
    /// Keep the previous side this close to the aim line, in pixels.
    pub pole_deadband: f64,
}

impl Default for Rig {
    fn default() -> Self {
        Self { version: 1, bend: Bend::Pole, target_offset: [0.0; 2], pole_deadband: 0.5 }
    }
}

/// Native role IDs. Each role must be an independent, unparented pivot.
/// The only possible feedback edge in this graph is a control aliasing a driven role.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bindings {
    pub root: u64,
    pub elbow: u64,
    pub tip: u64,
    pub target: u64,
    pub pole: u64,
}

impl Bindings {
    pub fn validate(self) -> Result<(), &'static str> {
        let ids = [self.root, self.elbow, self.tip, self.target, self.pole];
        for (i, id) in ids.iter().enumerate() {
            if ids[..i].contains(id) {
                return Err("Use five distinct layers. A control cannot depend on a driven pivot.");
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rest {
    pub root: Point,
    pub elbow: Point,
    pub tip: Point,
    /// Native root and elbow rotations, in degrees.
    pub rotation: [f64; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub tick: i64,
    pub target: Point,
    pub pole: Point,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub tick: i64,
    pub elbow: Point,
    pub tip: Point,
    /// Absolute native rotations in the same order as Rest.
    pub rotation: [f64; 2],
    pub clamped: bool,
}

fn sub([x, y]: Point, [u, v]: Point) -> Point {
    [x - u, y - v]
}

fn add([x, y]: Point, [u, v]: Point) -> Point {
    [x + u, y + v]
}

fn scale([x, y]: Point, n: f64) -> Point {
    [x * n, y * n]
}

fn length([x, y]: Point) -> f64 {
    x.hypot(y)
}

fn perp([x, y]: Point) -> Point {
    [-y, x]
}

fn cross([x, y]: Point, [u, v]: Point) -> f64 {
    x * v - y * u
}

fn delta(a: Point, b: Point) -> f64 {
    cross(a, b).atan2(a[0] * b[0] + a[1] * b[1]).to_degrees()
}

fn bounded(p: Point) -> bool {
    p.into_iter().all(|v| v.abs() <= LIMIT)
}

struct Chain {
    root: Point,
    upper: f64,
    lower: f64,
    aim: Point,
    side: f64,
    previous: [Point; 2],
    rotation: [f64; 2],
}

impl Chain {
    fn new(rest: Rest) -> Result<Self, &'static str> {
        if ![rest.root, rest.elbow, rest.tip, rest.rotation].into_iter().all(bounded) {
            return Err("Use finite rest pivots and rotations within one million pixels or degrees.");
        }
        let a = sub(rest.elbow, rest.root);
        let b = sub(rest.tip, rest.elbow);
        let upper = length(a);
        let lower = length(b);
        if upper < 0.001 || lower < 0.001 {
            return Err("Both rest bones must be at least 0.001 pixels long.");
        }
        let axis = sub(rest.tip, rest.root);
        let aim = if length(axis) > EPS { scale(axis, 1.0 / length(axis)) } else { perp(scale(a, -1.0 / upper)) };
        let side = if cross(aim, a) < -EPS { -1.0 } else { 1.0 };
        Ok(Self { root: rest.root, upper, lower, aim, side, previous: [a, b], rotation: rest.rotation })
    }

    fn solve(&mut self, rig: Rig, sample: Sample) -> Result<Pose, &'static str> {
        if !bounded(sample.target) || !bounded(sample.pole) {
            return Err("Use finite target and pole positions within one million pixels.");
        }
        let target = sub(add(sample.target, rig.target_offset), self.root);
        let pole = sub(sample.pole, self.root);
        let distance = length(target);
        let (a, b) = (self.upper, self.lower);
        let inner = (a - b).abs();
        let outer = a + b;
        let reach = distance.clamp(inner, outer);
        // Near the origin there is no reliable new aim. Retain the last axis.
        if distance > EPS {
            self.aim = scale(target, 1.0 / distance);
        }
        let offset = cross(self.aim, pole);
        self.side = match rig.bend {
            Bend::Clockwise => 1.0,
            Bend::Counterclockwise => -1.0,
            Bend::Pole if offset.abs() > rig.pole_deadband.max(EPS) => offset.signum(),
            Bend::Pole => self.side,
        };
        // Factor the difference of squares to retain precision near a full fold.
        // Exact reach limits have zero height, even for very unequal bones.
        let (along, height) = if reach == 0.0 {
            (0.0, a)
        } else if reach == inner {
            (if a > b { a } else { -a }, 0.0)
        } else if reach == outer {
            (a, 0.0)
        } else {
            let x = (0.5 * (reach + (a - b) * outer / reach)).clamp(-a, a);
            // Normalize each small factor before multiplication to avoid underflow.
            let h = 0.5 * ((outer - reach) * (outer + reach) * ((reach - inner) / reach) * ((reach + inner) / reach)).sqrt();
            (x, h)
        };
        let upper = add(scale(self.aim, along), scale(perp(self.aim), self.side * height));
        let end = scale(self.aim, reach);
        let lower = sub(end, upper);
        // Increment from the previous segment, preserving artwork's rest orientation.
        self.rotation[0] += delta(self.previous[0], upper);
        self.rotation[1] += delta(self.previous[1], lower);
        self.previous = [upper, lower];
        Ok(Pose { tick: sample.tick, elbow: add(self.root, upper), tip: add(self.root, end), rotation: self.rotation, clamped: distance != reach })
    }
}

impl Rig {
    pub fn validate(self) -> Result<(), &'static str> {
        if self.version != 1 || !bounded(self.target_offset) || !(0.0..=LIMIT).contains(&self.pole_deadband) {
            return Err("Use rig version 1, bounded target offsets and a nonnegative pole deadband up to one million pixels.");
        }
        Ok(())
    }

    /// One sample gives a static solve. A series yields an atomic, tick-ordered proposal.
    pub fn bake(self, bindings: Bindings, rest: Rest, samples: &[Sample], stopped: impl Fn() -> bool) -> Result<Vec<Pose>, &'static str> {
        self.validate()?;
        bindings.validate()?;
        if !(1..=MAX_SAMPLES).contains(&samples.len()) {
            return Err("Choose one to 4096 rig samples.");
        }
        let mut chain = Chain::new(rest)?;
        let mut poses = Vec::with_capacity(samples.len());
        let mut last = None;
        for &sample in samples {
            if stopped() {
                return Err("Rig bake cancelled.");
            }
            if last.is_some_and(|tick| tick >= sample.tick) {
                return Err("Rig sample times must strictly increase.");
            }
            poses.push(chain.solve(self, sample)?);
            last = Some(sample.tick);
        }
        if stopped() {
            return Err("Rig bake cancelled.");
        }
        Ok(poses)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    const RIG: Rig = Rig { version: 1, bend: Bend::Pole, target_offset: [0.0; 2], pole_deadband: 0.1 };
    const IDS: Bindings = Bindings { root: 1, elbow: 2, tip: 3, target: 4, pole: 5 };
    const REST: Rest = Rest { root: [0.0, 0.0], elbow: [3.0, 4.0], tip: [6.0, 0.0], rotation: [27.0, -15.0] };

    fn sample(tick: i64, target: Point, pole: Point) -> Sample {
        Sample { tick, target, pole }
    }

    fn near(x: f64, y: f64) {
        assert!((x - y).abs() < 1e-7, "{x} differs from {y}");
    }

    fn same_point(a: Point, b: Point) {
        near(length(sub(a, b)), 0.0);
    }

    fn rotate([x, y]: Point, degrees: f64) -> Point {
        let (s, c) = degrees.to_radians().sin_cos();
        [c * x - s * y, s * x + c * y]
    }

    #[test]
    fn native_rotations_reconstruct_both_segments_from_rest() {
        let rig = Rig { target_offset: [1.0, -2.0], ..RIG };
        let poses = rig.bake(IDS, REST, &[sample(-2, [5.0, 2.0], [0.0, 5.0]), sample(9, [-1.0, 8.0], [-5.0, 0.0])], || false).unwrap();
        same_point(poses[0].rotation, REST.rotation);
        same_point(poses[1].elbow, [-4.0, 3.0]);
        same_point(poses[1].tip, [0.0, 6.0]);
        for pose in poses {
            let upper = rotate(sub(REST.elbow, REST.root), pose.rotation[0] - REST.rotation[0]);
            let lower = rotate(sub(REST.tip, REST.elbow), pose.rotation[1] - REST.rotation[1]);
            same_point(add(REST.root, upper), pose.elbow);
            same_point(add(pose.elbow, lower), pose.tip);
        }
    }

    #[test]
    fn tiny_target_does_not_collapse_a_folded_rest_pose() {
        let rest = Rest { tip: REST.root, ..REST };
        let input = sample(0, [1e-250, 0.0], [0.0; 2]);
        let pose = RIG.bake(IDS, rest, &[input], || false).unwrap()[0];
        same_point(pose.elbow, rest.elbow);
        same_point(pose.rotation, rest.rotation);
        same_point(pose.tip, rest.root);
    }

    #[test]
    fn pole_hysteresis_survives_extension_and_fold() {
        let poses = RIG
            .bake(
                IDS,
                REST,
                &[
                    sample(0, REST.tip, [1.0, 0.0]),
                    sample(1, REST.tip, [1.0, -1.0]),
                    sample(2, [12.0, 0.0], [1.0, 0.01]),
                    sample(3, [0.0; 2], [0.0; 2]),
                    sample(4, REST.tip, [1.0, 0.02]),
                    sample(5, REST.tip, [1.0, 1.0]),
                ],
                || false,
            )
            .unwrap();
        same_point(poses[0].elbow, REST.elbow);
        assert!(poses[1].elbow[1] < 0.0);
        assert!(poses[2].clamped);
        same_point(poses[2].tip, [10.0, 0.0]);
        same_point(poses[3].elbow, [0.0, -5.0]);
        same_point(poses[3].tip, REST.root);
        assert!(!poses[3].clamped);
        same_point(poses[4].elbow, poses[1].elbow);
        same_point(poses[5].elbow, REST.elbow);
    }

    #[test]
    fn unequal_bones_clamp_in_either_order_about_a_translated_root() {
        for (a, b) in [(9.0, 2.0), (2.0, 9.0)] {
            let rest = Rest { root: [100.0, 80.0], elbow: [100.0 + a, 80.0], tip: [100.0 + a + b, 80.0], ..REST };
            let samples = [0.0, 3.0, 7.0, 7.001, 9.0, 10.999, 11.0, 100.0].map(|d| sample((d * 1000.0) as i64, [100.0, 80.0 + d], rest.root));
            for (pose, input) in RIG.bake(IDS, rest, &samples, || false).unwrap().iter().zip(samples) {
                near(length(sub(pose.elbow, rest.root)), a);
                near(length(sub(pose.tip, pose.elbow)), b);
                let distance = length(sub(input.target, rest.root));
                near(length(sub(pose.tip, rest.root)), distance.clamp(7.0, 11.0));
                assert_eq!(pose.clamped, !(7.0..=11.0).contains(&distance));
                assert_eq!(pose.tick, input.tick);
            }
        }
    }

    #[test]
    fn fixed_branches_ignore_pole_and_preserve_turns_across_angle_wrap() {
        for (bend, sign) in [(Bend::Clockwise, 1.0), (Bend::Counterclockwise, -1.0)] {
            let inputs: Vec<_> = (0..=72)
                .map(|i| {
                    let target = rotate(REST.tip, i as f64 * 10.0);
                    sample(i, target, scale(perp(target), -sign))
                })
                .collect();
            let poses = Rig { bend, ..RIG }.bake(IDS, REST, &inputs, || false).unwrap();
            for (pose, input) in poses.iter().zip(inputs) {
                assert!(sign * cross(input.target, pose.elbow) > 0.0);
                same_point(pose.tip, input.target);
                for j in 0..2 {
                    near(pose.rotation[j] - poses[0].rotation[j], pose.tick as f64 * 10.0);
                }
            }
        }
    }

    #[test]
    fn refuse_feedback_and_broken_inputs_even_after_valid_prefix() {
        let good = sample(0, REST.tip, REST.elbow);
        for ids in [Bindings { target: IDS.root, ..IDS }, Bindings { pole: IDS.tip, ..IDS }, Bindings { elbow: IDS.root, ..IDS }] {
            assert!(RIG.bake(ids, REST, &[good], || false).is_err());
        }
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e100] {
            let invalid = [bad, 0.0];
            for rest in [
                Rest { elbow: REST.root, ..REST },
                Rest { tip: REST.elbow, ..REST },
                Rest { root: invalid, ..REST },
                Rest { rotation: invalid, ..REST },
            ] {
                assert!(RIG.bake(IDS, rest, &[good], || false).is_err());
            }
            assert!(Rig { target_offset: invalid, ..RIG }.validate().is_err());
            assert!(Rig { pole_deadband: bad, ..RIG }.validate().is_err());
            for tail in [sample(1, invalid, REST.elbow), sample(1, REST.tip, invalid), good, Sample { tick: -1, ..good }] {
                assert!(RIG.bake(IDS, REST, &[good, tail], || false).is_err());
            }
        }
    }

    #[test]
    fn bounded_and_cancellable_through_final_handoff() {
        let inputs: Vec<_> = (0..=MAX_SAMPLES).map(|i| sample(i as i64, REST.tip, REST.elbow)).collect();
        assert!(RIG.bake(IDS, REST, &[], || false).is_err());
        assert!(RIG.bake(IDS, REST, &inputs, || false).is_err());
        let full = &inputs[..MAX_SAMPLES];
        assert_eq!(RIG.bake(IDS, REST, full, || false).unwrap().len(), full.len());
        for stop_at in [0, full.len() / 2, full.len()] {
            let calls = Cell::new(0);
            let stopped = || {
                let n = calls.get();
                calls.set(n + 1);
                n >= stop_at
            };
            assert!(RIG.bake(IDS, REST, full, stopped).is_err());
            assert_eq!(calls.get(), stop_at + 1);
        }
    }
}
