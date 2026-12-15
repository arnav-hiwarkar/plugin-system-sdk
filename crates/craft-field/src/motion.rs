//! Bounded transform tracks and a deterministic sphere contact solver for native key baking.
use crate::{
    Field,
    formation::{Formation, Instance},
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Motion {
    pub text_only: bool,
    pub stagger: f32,
    pub travel: [f32; 2],
    pub fade: bool,
}

impl Default for Motion {
    fn default() -> Self {
        Self { text_only: false, stagger: 0.45, travel: [0.0, 0.15], fade: true }
    }
}

impl Motion {
    pub const LIMIT: usize = 12;
    pub const SAMPLES: usize = 33;
    pub fn validate(self) -> Result<(), &'static str> {
        if !(0.0..=0.9).contains(&self.stagger) || !self.travel.into_iter().all(|v| (-2.0..=2.0).contains(&v)) {
            return Err("Use 0–90% stagger and travel within two composition dimensions.");
        }
        Ok(())
    }

    /// Layer-major tracks. Source is local progress, normalized layer index, and global time.
    /// XY describe progress toward the resting position. Z supplies an opacity multiplier.
    pub fn tracks(self, field: Option<&Field>, count: usize) -> Result<Vec<Vec<[f32; 3]>>, &'static str> {
        self.validate()?;
        if !(1..=Self::LIMIT).contains(&count) {
            return Err("Select one to twelve layers for motion.");
        }
        let mut kernel = field.map(|f| f.prepare(Self::SAMPLES, count)).transpose()?;
        let mut tracks = Vec::with_capacity(count);
        for i in 0..count {
            let u = i as f32 / (count - 1).max(1) as f32;
            let mut samples = Vec::with_capacity(Self::SAMPLES);
            for j in 0..Self::SAMPLES {
                let t = j as f32 / (Self::SAMPLES - 1) as f32;
                let local = if count == 1 { t } else { ((t - self.stagger * u) / (1.0 - self.stagger)).clamp(0.0, 1.0) };
                samples.push(if field.is_some() { [local, u, t] } else { [local * local * (3.0 - 2.0 * local); 3] });
            }
            if let Some(k) = kernel.as_mut() {
                k.row(i, &mut samples)?;
            }
            for v in &mut samples {
                *v = [(1.0 - v[0]) * self.travel[0], (1.0 - v[1]) * self.travel[1], if self.fade { v[2] } else { 1.0 }];
            }
            tracks.push(samples);
        }
        Ok(tracks)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Simulation {
    pub version: u8,
    pub seconds: f32,
    pub gravity: [f32; 3],
    pub velocity: [f32; 3],
    pub bounce: f32,
    pub drag: f32,
    pub floor: f32,
    pub tether: f32,
    pub pin_first: bool,
}

impl Default for Simulation {
    fn default() -> Self {
        Self {
            version: 1,
            seconds: 2.0,
            gravity: [0.0, 1.0, 0.0],
            velocity: [0.18, 0.0, 0.0],
            bounce: 0.65,
            drag: 0.08,
            floor: 0.44,
            tether: 0.0,
            pin_first: false,
        }
    }
}
type V = [f32; 3];
fn sub(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] - b[i])
}
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn add(a: &mut V, b: V, k: f32) {
    for c in 0..3 {
        a[c] += b[c] * k;
    }
}

impl Simulation {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.version != 1
            || !(0.1..=4.0).contains(&self.seconds)
            || !(-1.0..=1.0).contains(&self.floor)
            || ![self.bounce, self.drag, self.tether].into_iter().all(|v| (0.0..=1.0).contains(&v))
            || !self.gravity.into_iter().chain(self.velocity).all(|v| (-4.0..=4.0).contains(&v))
        {
            return Err("Use simulation v1, 0.1–4 s, gravity and velocity within ±4, floor within ±1, and unit bounce, drag and tether.");
        }
        Ok(())
    }
    /// Use a sphere proxy per instance. Integrate eight fixed substeps between each pair
    /// of native poses. Springs connect adjacent centers at their original separation.
    pub fn poses(&self, layout: &Formation, field: Option<&Field>, stopped: impl Fn() -> bool) -> Result<Vec<Instance>, &'static str> {
        self.validate()?;
        layout.admit_motion(true)?;
        if stopped() {
            return Err("Simulation cancelled.");
        }
        let mut bodies = layout.instances(field)?;
        let n = bodies.len();
        if self.pin_first && n == 1 {
            return Err("An anchored simulation needs a second body.");
        }
        let mut velocity = vec![self.velocity; n];
        let fixed = usize::from(self.pin_first);
        if self.pin_first {
            velocity[0] = [0.0; 3];
        }
        for (i, body) in bodies.iter_mut().enumerate() {
            let limit = self.floor - body.size * 0.5;
            if body.center[1] > limit {
                if i < fixed {
                    return Err("The anchored body intersects the floor. Raise the first body or move the floor down.");
                }
                body.center[1] = limit;
                if velocity[i][1] > 0.0 {
                    velocity[i][1] *= -self.bounce;
                }
            }
        }
        let rest: Vec<_> = bodies
            .windows(2)
            .map(|pair| {
                let v = sub(pair[1].center, pair[0].center);
                dot(v, v).sqrt().max((pair[0].size + pair[1].size) * 0.5)
            })
            .collect();
        let mut out = Vec::with_capacity(Formation::SAMPLES * n);
        let dt = self.seconds / ((Formation::SAMPLES - 1) * 8) as f32;
        let damping = (-self.drag * dt * 4.0).exp();
        out.extend_from_slice(&bodies);
        for _ in 1..Formation::SAMPLES {
            for _ in 0..8 {
                if stopped() {
                    return Err("Simulation cancelled.");
                }
                if self.tether > 0.0 {
                    for i in 1..n {
                        let delta = sub(bodies[i].center, bodies[i - 1].center);
                        let distance = dot(delta, delta).sqrt().max(1e-6);
                        let impulse = dt * self.tether * 180.0 * (distance - rest[i - 1]) / distance;
                        add(&mut velocity[i], delta, -impulse);
                        if i > fixed {
                            add(&mut velocity[i - 1], delta, impulse);
                        }
                    }
                }
                for i in fixed..n {
                    add(&mut velocity[i], self.gravity, dt);
                    velocity[i] = velocity[i].map(|v| (v * damping).clamp(-12.0, 12.0));
                    add(&mut bodies[i].center, velocity[i], dt);
                }
                for i in 0..n {
                    for j in i + 1..n {
                        let d = sub(bodies[j].center, bodies[i].center);
                        let gap = (bodies[i].size + bodies[j].size) * 0.5;
                        let d2 = dot(d, d);
                        if d2 >= gap * gap {
                            continue;
                        }
                        let distance = d2.sqrt();
                        let normal = if distance > 1e-6 {
                            d.map(|x| x / distance)
                        } else {
                            let mut axis = [0.0; 3];
                            axis[(i + j) % 3] = 1.0;
                            axis
                        };
                        let share = if i < fixed { 1.0 } else { 0.5 };
                        let separation = (gap - distance) * share;
                        let speed = dot(sub(velocity[j], velocity[i]), normal);
                        let impulse = -(1.0 + self.bounce) * speed.min(0.0) * share;
                        add(&mut bodies[j].center, normal, separation);
                        add(&mut velocity[j], normal, impulse);
                        if i >= fixed {
                            add(&mut bodies[i].center, normal, -separation);
                            add(&mut velocity[i], normal, -impulse);
                        }
                    }
                }
                for i in fixed..n {
                    let limit = self.floor - bodies[i].size * 0.5;
                    if bodies[i].center[1] > limit {
                        bodies[i].center[1] = limit;
                        if velocity[i][1] > 0.0 {
                            velocity[i][1] *= -self.bounce;
                        }
                    }
                    if !bodies[i].center.into_iter().all(|v| (-8.0..=8.0).contains(&v)) {
                        return Err("Motion leaves the eight-span limit. Reduce the launch speed, gravity or duration.");
                    }
                }
            }
            out.extend_from_slice(&bodies);
        }
        Ok(out)
    }
}
