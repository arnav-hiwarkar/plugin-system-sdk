//! Seeded fixed-step particle swarm advected by a divergence-free flow field on a wrapping unit
//! square. Time maps to a whole step count, so a seek lands on the same state however it was
//! reached, and shutter samples inside a step extrapolate from that step instead of advancing it.
//!
//! This is not a fluid solver: the field is prescribed (curl of a seeded stream function), with no
//! pressure solve, no viscosity, no particle-particle forces, no collisions and no coupling back
//! from particles to the field. Results are bit-identical for one build on one platform; `sin` and
//! `cos` come from the platform maths library, so other platforms may differ in the last bits.

pub mod player;
use std::f32::consts::TAU;

const MAX_PARTICLES: usize = 4096;
const MAX_TIME: f64 = 600.0;
const MAX_WORK: u64 = 20_000_000;

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    Count,
    Rate,
    NonFinite,
    Time,
    TooMuchWork,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Particle {
    pub position: [f32; 2],
    pub velocity: [f32; 2],
}

pub struct Swarm {
    seed: u64,
    count: usize,
    rate: u32,
    /// Field speed scale and how fast particles relax toward the field, per second.
    strength: f32,
    drag: f32,
    phases: [f32; 4],
    step: u64,
    particles: Vec<Particle>,
    /// Total steps simulated since creation, including re-simulation after backward seeks.
    pub steps_simulated: u64,
}

fn splitmix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn unit(state: &mut u64) -> f32 {
    (splitmix(state) >> 40) as f32 / (1u64 << 24) as f32
}

impl Swarm {
    pub fn new(seed: u64, count: usize, rate: u32, strength: f32, drag: f32) -> Result<Self, Refusal> {
        if !(1..=MAX_PARTICLES).contains(&count) {
            return Err(Refusal::Count);
        }
        if !(24..=240).contains(&rate) {
            return Err(Refusal::Rate);
        }
        if !strength.is_finite() || !drag.is_finite() {
            return Err(Refusal::NonFinite);
        }
        // drag * dt must stay below 1 for the explicit relaxation to be stable.
        if !(0.0..=4.0).contains(&strength) || !(0.0..=20.0).contains(&drag) {
            return Err(Refusal::Rate);
        }
        let mut rng = seed;
        let phases = std::array::from_fn(|_| unit(&mut rng) * TAU);
        let mut swarm = Swarm { seed, count, rate, strength, drag, phases, step: 0, particles: Vec::new(), steps_simulated: 0 };
        swarm.reset();
        Ok(swarm)
    }

    fn reset(&mut self) {
        let mut rng = self.seed ^ 0xA5A5_A5A5_A5A5_A5A5;
        self.particles.clear();
        self.particles.extend((0..self.count).map(|_| Particle { position: [unit(&mut rng), unit(&mut rng)], velocity: [0.0; 2] }));
        self.step = 0;
    }

    /// Velocity of the flow field at a point: the curl of
    /// psi = sin(2 pi x + a) sin(2 pi y + b) + 0.5 sin(4 pi x + c) sin(4 pi y + d), scaled.
    /// Being a curl, its divergence is zero.
    pub fn field(&self, point: [f32; 2]) -> [f32; 2] {
        flow(self.phases, self.strength, point)
    }

    fn advance(&mut self) {
        let dt = 1.0 / self.rate as f32;
        let blend = self.drag * dt;
        let (phases, strength) = (self.phases, self.strength);
        for p in &mut self.particles {
            let f = flow(phases, strength, p.position);
            let v = [p.velocity[0] + (f[0] - p.velocity[0]) * blend, p.velocity[1] + (f[1] - p.velocity[1]) * blend];
            let position = [(p.position[0] + v[0] * dt).rem_euclid(1.0), (p.position[1] + v[1] * dt).rem_euclid(1.0)];
            *p = Particle { position, velocity: v };
        }
        self.step += 1;
        self.steps_simulated += 1;
    }

    fn step_for(&self, time: f64) -> Result<(u64, f32), Refusal> {
        if !time.is_finite() {
            return Err(Refusal::NonFinite);
        }
        if !(0.0..=MAX_TIME).contains(&time) {
            return Err(Refusal::Time);
        }
        let steps = time * f64::from(self.rate);
        // Snap values within float noise of a step boundary onto it.
        let whole = (steps + 1e-9).floor();
        let fraction = (steps - whole).max(0.0) as f32;
        Ok((whole as u64, fraction))
    }

    /// Simulated state at the last whole step at or before `time` seconds.
    pub fn seek(&mut self, time: f64) -> Result<&[Particle], Refusal> {
        let (target, _) = self.step_for(time)?;
        let from = if target < self.step { 0 } else { self.step };
        if (target - from).saturating_mul(self.count as u64) > MAX_WORK {
            return Err(Refusal::TooMuchWork);
        }
        if target < self.step {
            self.reset();
        }
        while self.step < target {
            self.advance();
        }
        Ok(&self.particles)
    }

    /// Positions for one shutter sample at `time`: the state of its whole step, moved along each
    /// particle's velocity for the remaining fraction of a step. Never simulates past that step.
    pub fn sample(&mut self, time: f64) -> Result<Vec<[f32; 2]>, Refusal> {
        let (_, fraction) = self.step_for(time)?;
        let dt = fraction / self.rate as f32;
        Ok(self
            .seek(time)?
            .iter()
            .map(|p| [(p.position[0] + p.velocity[0] * dt).rem_euclid(1.0), (p.position[1] + p.velocity[1] * dt).rem_euclid(1.0)])
            .collect())
    }

    pub fn step(&self) -> u64 {
        self.step
    }
}

fn flow([a, b, c, d]: [f32; 4], strength: f32, [x, y]: [f32; 2]) -> [f32; 2] {
    let (sx, cx) = (TAU * x + a).sin_cos();
    let (sy, cy) = (TAU * y + b).sin_cos();
    let (sx2, cx2) = (2.0 * TAU * x + c).sin_cos();
    let (sy2, cy2) = (2.0 * TAU * y + d).sin_cos();
    let dpsi_dy = TAU * sx * cy + TAU * sx2 * cy2;
    let dpsi_dx = TAU * cx * sy + TAU * cx2 * sy2;
    let k = strength / TAU;
    [k * dpsi_dy, -k * dpsi_dx]
}

/// FNV-1a over the exact bits of every position and velocity.
pub fn fingerprint(particles: &[Particle]) -> u64 {
    let mut hash = 0xCBF2_9CE4_8422_2325u64;
    for p in particles {
        for v in [p.position[0], p.position[1], p.velocity[0], p.velocity[1]] {
            for byte in v.to_bits().to_le_bytes() {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3);
            }
        }
    }
    hash
}

/// Runs 512 particles for two seconds at 60 steps per second and reports measured behaviour.
pub fn demo() -> String {
    let Ok(mut swarm) = Swarm::new(7, 512, 60, 0.6, 6.0) else {
        return "swarm demo: refused".to_string();
    };
    let Ok(start) = swarm.seek(0.0).map(<[Particle]>::to_vec) else {
        return "swarm demo: seek refused".to_string();
    };
    let Ok(at_two) = swarm.seek(2.0).map(fingerprint) else {
        return "swarm demo: seek refused".to_string();
    };
    let state = swarm.particles.clone();
    let mean_speed = state.iter().map(|p| p.velocity[0].hypot(p.velocity[1])).sum::<f32>() / state.len() as f32;
    let travelled = state
        .iter()
        .zip(&start)
        .map(|(a, b)| {
            let d = |i: usize| {
                let raw = (a.position[i] - b.position[i]).abs();
                raw.min(1.0 - raw)
            };
            d(0).hypot(d(1))
        })
        .sum::<f32>()
        / state.len() as f32;
    // Central-difference divergence of the field on a 32x32 grid.
    let h = 1e-3f32;
    let mut max_div = 0.0f32;
    for gy in 0..32 {
        for gx in 0..32 {
            let p = [gx as f32 / 32.0 + 0.01, gy as f32 / 32.0 + 0.01];
            let dx = (swarm.field([p[0] + h, p[1]])[0] - swarm.field([p[0] - h, p[1]])[0]) / (2.0 * h);
            let dy = (swarm.field([p[0], p[1] + h])[1] - swarm.field([p[0], p[1] - h])[1]) / (2.0 * h);
            max_div = max_div.max((dx + dy).abs());
        }
    }
    let before_shutter = swarm.steps_simulated;
    let samples: Vec<_> = (0..8).map(|k| swarm.sample(2.0 + f64::from(k) / (8.0 * 2.0 * 60.0))).collect();
    let shutter_steps = swarm.steps_simulated - before_shutter;
    let rewound = swarm.seek(1.0).is_ok();
    let after_rewind = swarm.seek(2.0).map(fingerprint).ok().filter(|_| rewound);
    let mut grid = [[0u32; 24]; 8];
    for p in &state {
        grid[((p.position[1] * 8.0) as usize).min(7)][((p.position[0] * 24.0) as usize).min(23)] += 1;
    }
    let mut out = String::from("swarm demo, 512 particles, seed 7, 60 steps/s, density at t=2s:\n");
    for row in grid {
        out.extend(row.iter().map(|&n| match n {
            0 => ' ',
            1 => '.',
            2..=3 => ':',
            4..=6 => '*',
            _ => '#',
        }));
        out.push('\n');
    }
    out.push_str(&format!(
        "step {} fingerprint {at_two:016x}; mean speed {mean_speed:.3}/s; mean wrapped displacement {travelled:.3}\n",
        swarm.step()
    ));
    out.push_str(&format!("field max |divergence| by central difference: {max_div:.2e} (field speed scale 0.6)\n"));
    out.push_str(&format!(
        "8 shutter samples in half a step: {} extra steps simulated, {} samples ok\n",
        shutter_steps,
        samples.iter().filter(|s| s.is_ok()).count()
    ));
    out.push_str(&format!("seek 2s -> 1s -> 2s fingerprint matches: {}\n", after_rewind == Some(at_two)));
    out.push_str("limits: prescribed field, no pressure, viscosity, collisions or two-way coupling; wrap-around domain\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn swarm(seed: u64) -> Swarm {
        Swarm::new(seed, 300, 60, 0.8, 5.0).unwrap()
    }

    #[test]
    fn seek_is_path_independent() {
        let mut direct = swarm(3);
        let want = fingerprint(direct.seek(3.0).unwrap());
        let mut wandering = swarm(3);
        for t in [5.0, 0.5, 2.9, 4.0, 1.0] {
            wandering.seek(t).unwrap();
        }
        assert_eq!(fingerprint(wandering.seek(3.0).unwrap()), want);
        // And the swarm did move.
        assert_ne!(fingerprint(swarm(3).seek(0.0).unwrap()), want);
    }

    #[test]
    fn seed_changes_result() {
        assert_ne!(fingerprint(swarm(1).seek(1.0).unwrap()), fingerprint(swarm(2).seek(1.0).unwrap()));
    }

    #[test]
    fn shutter_samples_do_not_advance_the_simulation() {
        let mut s = swarm(4);
        s.seek(1.0).unwrap();
        let (step, done) = (s.step(), s.steps_simulated);
        let samples: Vec<_> = (0..16).map(|k| s.sample(1.0 + f64::from(k) / (16.0 * 60.0)).unwrap()).collect();
        assert_eq!((s.step(), s.steps_simulated), (step, done));
        // Samples spread along the motion, and the next whole step continues from the extrapolation.
        assert_ne!(samples[0], samples[15]);
        let next = s.sample(1.0 + 1.0 / 60.0).unwrap();
        assert_eq!(s.step(), step + 1);
        let gap = |a: &[[f32; 2]], b: &[[f32; 2]]| a.iter().zip(b).map(|(p, q)| (p[0] - q[0]).abs().min(1.0 - (p[0] - q[0]).abs())).sum::<f32>();
        assert!(gap(&samples[15], &next) < gap(&samples[0], &next));
    }

    #[test]
    fn flow_field_is_divergence_free_and_moves_particles() {
        let s = swarm(9);
        let h = 1e-3f32;
        for i in 0..50 {
            let p = [(i as f32 * 0.137).fract(), (i as f32 * 0.291).fract()];
            let du_dx = (s.field([p[0] + h, p[1]])[0] - s.field([p[0] - h, p[1]])[0]) / (2.0 * h);
            let dv_dy = (s.field([p[0], p[1] + h])[1] - s.field([p[0], p[1] - h])[1]) / (2.0 * h);
            // Each term can be large; their sum must vanish up to finite-difference error.
            assert!((du_dx + dv_dy).abs() < 0.01 * (du_dx.abs() + dv_dy.abs()) + 1e-2, "divergence at {p:?}");
        }
        let mut moving = swarm(9);
        let state = moving.seek(2.0).unwrap();
        assert!(state.iter().all(|p| (0.0..1.0).contains(&p.position[0]) && (0.0..1.0).contains(&p.position[1])));
        assert!(state.iter().any(|p| p.velocity[0].hypot(p.velocity[1]) > 0.01));
    }

    #[test]
    fn refuses_invalid_requests() {
        assert_eq!(Swarm::new(0, 0, 60, 1.0, 1.0).err(), Some(Refusal::Count));
        assert_eq!(Swarm::new(0, 4097, 60, 1.0, 1.0).err(), Some(Refusal::Count));
        assert_eq!(Swarm::new(0, 10, 1000, 1.0, 1.0).err(), Some(Refusal::Rate));
        assert_eq!(Swarm::new(0, 10, 60, f32::NAN, 1.0).err(), Some(Refusal::NonFinite));
        assert_eq!(Swarm::new(0, 10, 60, 1.0, 100.0).err(), Some(Refusal::Rate));
        let mut s = swarm(0);
        assert_eq!(s.seek(f64::NAN).err(), Some(Refusal::NonFinite));
        assert_eq!(s.seek(-1.0).err(), Some(Refusal::Time));
        assert_eq!(s.seek(601.0).err(), Some(Refusal::Time));
        let mut big = Swarm::new(0, 4096, 240, 1.0, 1.0).unwrap();
        assert_eq!(big.seek(600.0).err(), Some(Refusal::TooMuchWork));
        assert_eq!(big.step(), 0);
    }

    #[test]
    fn demo_reports_measurements() {
        let report = demo();
        assert_eq!(report, demo());
        assert!(report.contains("0 extra steps simulated"));
        assert!(report.contains("fingerprint matches: true"));
    }
}
