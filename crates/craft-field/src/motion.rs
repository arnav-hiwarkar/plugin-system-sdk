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
    /// Simulation v2 uses a circular proxy at each selected pivot. Units are
    /// fractions of the composition's shorter dimension.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_radius: Option<f32>,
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
            layer_radius: None,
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

type FloorSupport<'a> = dyn Fn(usize, &Instance) -> Result<f64, &'static str> + 'a;

impl Simulation {
    pub fn validate(&self) -> Result<(), &'static str> {
        match (self.version, self.layer_radius) {
            (1, None) => {}
            (2, Some(radius)) if (0.005..=0.25).contains(&radius) && self.gravity[2] == 0.0 && self.velocity[2] == 0.0 => {}
            _ => return Err("Use simulation v1 for spheres, or v2 with a 0.005–0.25 layer radius and zero Z gravity and velocity for discs."),
        }
        if !(0.1..=4.0).contains(&self.seconds)
            || !(-1.0..=1.0).contains(&self.floor)
            || ![self.bounce, self.drag, self.tether].into_iter().all(|v| (0.0..=1.0).contains(&v))
            || !self.gravity.into_iter().chain(self.velocity).all(|v| (-4.0..=4.0).contains(&v))
        {
            return Err("Use 0.1–4 s, gravity and velocity within ±4, floor within ±1, and unit bounce, drag and tether.");
        }
        Ok(())
    }
    /// Use a sphere proxy per instance. Integrate eight fixed substeps between each pair
    /// of native poses. Springs connect adjacent centers at their original separation.
    pub fn poses(&self, layout: &Formation, field: Option<&Field>, stopped: impl Fn() -> bool) -> Result<Vec<Instance>, &'static str> {
        self.integrate(self.spheres(layout, field, &stopped)?, None, stopped)
    }

    /// Scale each collision diameter independently while preserving rendered sizes.
    /// The factors follow formation order and must be positive and at most sixteen.
    pub fn poses_with_scales(
        &self,
        layout: &Formation,
        field: Option<&Field>,
        diameter_scales: &[f32],
        stopped: impl Fn() -> bool,
    ) -> Result<Vec<Instance>, &'static str> {
        self.contacts(layout, field, Some(diameter_scales), None, &stopped)
    }

    /// Measure signed reach toward +Y in multiples of original size, once per fixed
    /// orientation (at most 48 calls). Negative reach places an off-center mesh
    /// above its origin. Optional diameter scales affect only pairs and springs.
    pub fn poses_with_floor_support(
        &self,
        layout: &Formation,
        field: Option<&Field>,
        diameter_scales: Option<&[f32]>,
        support: impl Fn(usize, &Instance) -> Result<f64, &'static str>,
        stopped: impl Fn() -> bool,
    ) -> Result<Vec<Instance>, &'static str> {
        self.contacts(layout, field, diameter_scales, Some(&support), &stopped)
    }

    fn contacts(
        &self,
        layout: &Formation,
        field: Option<&Field>,
        diameter_scales: Option<&[f32]>,
        support: Option<&FloorSupport<'_>>,
        stopped: &impl Fn() -> bool,
    ) -> Result<Vec<Instance>, &'static str> {
        if diameter_scales.is_some_and(|d| d.len() != usize::from(layout.count) || !d.iter().all(|&s| s > 0.0 && s <= 16.0)) {
            return Err("Supply one positive collision diameter scale up to 16 per solid.");
        }
        let mut bodies = self.spheres(layout, field, stopped)?;
        let mut limits = [0.0; Formation::MOTION_LIMIT as usize];
        if let Some(measure) = support {
            for (i, body) in bodies.iter().enumerate() {
                if stopped() {
                    return Err("Simulation cancelled.");
                }
                let reach = measure(i, body)?;
                let limit = f64::from(self.floor) - reach * f64::from(body.size);
                if !(-8.0..=8.0).contains(&reach) || !(-8.0..=8.0).contains(&limit) {
                    return Err("Keep floor support within eight object sizes and contact within eight layout spans.");
                }
                // Round toward the free side of the plane at the solver boundary.
                let rounded = limit as f32;
                limits[i] = if f64::from(rounded) > limit { rounded.next_down() } else { rounded };
            }
        }
        let floor_limits = support.map(|_| &limits[..bodies.len()]);
        let Some(diameter_scales) = diameter_scales else {
            return self.integrate(bodies, floor_limits, stopped);
        };
        let mut sizes = [0.0; Formation::MOTION_LIMIT as usize];
        for ((body, &scale), original) in bodies.iter_mut().zip(diameter_scales).zip(&mut sizes) {
            *original = body.size;
            body.size *= scale;
            if body.size == 0.0 {
                return Err("Collision diameter is too small.");
            }
        }
        let mut poses = self.integrate(bodies, floor_limits, stopped)?;
        for row in poses.chunks_exact_mut(diameter_scales.len()) {
            for (pose, size) in row.iter_mut().zip(sizes.iter()) {
                pose.size = *size;
            }
        }
        Ok(poses)
    }

    fn spheres(&self, layout: &Formation, field: Option<&Field>, stopped: &impl Fn() -> bool) -> Result<Vec<Instance>, &'static str> {
        self.validate()?;
        if self.layer_radius.is_some() {
            return Err("A Formation needs sphere simulation v1.");
        }
        layout.admit_motion(true)?;
        if stopped() {
            return Err("Simulation cancelled.");
        }
        layout.instances(field)
    }

    fn integrate(&self, mut bodies: Vec<Instance>, floor_limits: Option<&[f32]>, stopped: impl Fn() -> bool) -> Result<Vec<Instance>, &'static str> {
        let dimensions = if self.layer_radius.is_some() { 2 } else { 3 };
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
            let limit = floor_limits.map_or(self.floor - body.size * 0.5, |limits| limits[i]);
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
                            axis[(i + j) % dimensions] = 1.0;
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
                    let limit = floor_limits.map_or(self.floor - bodies[i].size * 0.5, |limits| limits[i]);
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

/// Approved 2D Position samples in composition pixels. Only the contact solver sees
/// these values. Package expressions receive the usual clocks and selection order.
#[derive(Clone, Copy, Debug)]
pub struct LayerPlane<'a> {
    pub size: [f32; 2],
    pub positions: &'a [[f32; 2]],
}

impl Motion {
    /// Compose physical displacement with the regular entrance offsets. A centered
    /// anchor and zero travel place the pivot on the simulated disc at each sample.
    /// Contact uses the pivots, before the authored entrance, fade or key thinning.
    pub fn simulated_tracks(
        self,
        simulation: &Simulation,
        plane: LayerPlane<'_>,
        field: Option<&Field>,
        stopped: impl Fn() -> bool,
    ) -> Result<Vec<Vec<[f32; 3]>>, &'static str> {
        simulation.validate()?;
        let radius = simulation.layer_radius.ok_or("Choose planar disc contacts for layer motion.")?;
        if self.text_only {
            return Err("Simulate whole layers only. Turn off text-only motion.");
        }
        let size = plane.size;
        let side = size[0].min(size[1]);
        if !size.into_iter().all(|v| (1.0..=1_048_576.0).contains(&v)) {
            return Err("Supply finite positive composition dimensions up to 1,048,576 pixels.");
        }
        let count = plane.positions.len();
        if !(1..=Self::LIMIT).contains(&count) {
            return Err("Choose one to twelve whole layers.");
        }
        if stopped() {
            return Err("Simulation cancelled.");
        }
        let mut bodies = Vec::with_capacity(count);
        for &[x, y] in plane.positions {
            let center = [(x - 0.5 * size[0]) / side, (y - 0.5 * size[1]) / side, 0.0];
            if !center.into_iter().all(|v| (-8.0..=8.0).contains(&v)) {
                return Err("Each selected pivot must be within eight short sides of the composition center.");
            }
            if center[1] > simulation.floor - radius {
                return Err("A selected disc starts below the floor. Raise that layer or lower the floor.");
            }
            bodies.push(Instance { center, size: 2.0 * radius, angles: [0.0; 3], color: [0.0; 3] });
        }
        let poses = simulation.integrate(bodies, None, stopped)?;
        let mut tracks = self.tracks(field, count)?;
        for (i, track) in tracks.iter_mut().enumerate() {
            for (pose, sample) in track.iter_mut().enumerate() {
                let delta = sub(poses[pose * count + i].center, poses[i].center);
                for axis in 0..2 {
                    sample[axis] += delta[axis] * side / size[axis];
                }
            }
        }
        Ok(tracks)
    }
}

#[cfg(test)]
mod collision_tests {
    use super::*;

    #[test]
    fn proxy_diameters_drive_contacts_without_changing_native_sizes() {
        let layout = Formation { count: 2, size: 0.1, ..Formation::default() };
        let sim = Simulation { floor: -0.8, ..Simulation::default() };
        let original = sim.poses(&layout, None, || false).unwrap();
        assert_eq!(original, sim.poses_with_scales(&layout, None, &[1., 1.], || false).unwrap());
        let scaled = sim.poses_with_scales(&layout, None, &[2., 0.5], || false).unwrap();
        for (i, (a, b)) in original.iter().zip(&scaled).enumerate() {
            assert_eq!(a.size, b.size);
            assert_eq!(a.color, b.color);
            let limit = sim.floor - a.size * [1.0, 0.25][i % 2];
            assert!(b.center[1] <= limit);
            if i < 2 {
                assert_eq!(b.center[1], limit);
            }
        }
        assert!(Simulation { pin_first: true, ..sim }.poses_with_scales(&layout, None, &[2., 1.], || false).is_err());
    }

    #[test]
    fn proxy_limits_and_cancellation_precede_output() {
        let layout = Formation { count: 1, ..Formation::default() };
        let sim = Simulation::default();
        for factors in [&[][..], &[0.0], &[-1.], &[f32::NAN], &[f32::INFINITY], &[16.1], &[1., 1.]] {
            assert!(sim.poses_with_scales(&layout, None, factors, || false).is_err());
        }
        assert!(sim.poses_with_scales(&layout, None, &[16.], || false).is_ok());
        assert!(sim.poses_with_scales(&layout, None, &[1.], || true).is_err());
    }

    #[test]
    fn signed_floor_support_is_independent_of_pair_scale() {
        let layout = Formation { count: 2, size: 0.125, ..Default::default() };
        let sim = Simulation { floor: -0.75, ..Default::default() };
        let poses = sim
            .poses_with_floor_support(
                &layout,
                None,
                Some(&[2.0, 0.5]),
                |i, body| {
                    assert_eq!(body.size, layout.size);
                    Ok([0.25, -0.125][i])
                },
                || false,
            )
            .unwrap();
        for (i, p) in poses.iter().enumerate() {
            let limit = [-0.78125, -0.734375][i % 2];
            assert!(p.center[1] <= limit);
            assert_eq!(p.size, layout.size);
            if i < 2 {
                assert_eq!(p.center[1], limit);
            }
        }
        for invalid in [f64::NAN, f64::INFINITY, -8.01, 8.01] {
            assert!(sim.poses_with_floor_support(&layout, None, None, |_, _| Ok(invalid), || false).is_err());
        }
        assert!(sim.poses_with_floor_support(&layout, None, None, |_, _| Ok(0.0), || true).is_err());
        let pinned = Simulation { pin_first: true, floor: 0.0625, ..sim };
        assert!(pinned.poses_with_floor_support(&layout, None, None, |_, _| Ok(1.0), || false).is_err());
    }
}
