use crate::{Field, Node};
use serde::{Deserialize, Serialize};

/// A deterministic particle layer. The recipe may remap time and modulate size and light.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drift {
    pub seed: u32,
    pub count: usize,
    pub speed: f32,
    pub drag: f32,
    pub seconds: f32,
    pub size: f32,
    pub intensity: f32,
    pub color: [f32; 3],
}

impl Default for Drift {
    fn default() -> Self {
        Self { seed: 41, count: 320, speed: 0.14, drag: 5.0, seconds: 4.0, size: 3.5, intensity: 1.4, color: [0.22, 0.65, 1.0] }
    }
}

impl Drift {
    pub const LEGACY_LIMIT: usize = 2048;
    pub const LIMIT: usize = 4096;
    pub const PARTICLE_SECONDS: usize = Self::LEGACY_LIMIT * 8;
    pub fn seconds_limit(count: usize) -> f32 {
        (Self::PARTICLE_SECONDS as f32 / count.max(1) as f32).min(8.0)
    }
    pub fn radius_limit(count: usize) -> f32 {
        ((Self::LEGACY_LIMIT * 24 * 24) as f32 / count.max(1) as f32).sqrt().min(24.0)
    }
    pub fn validate(self) -> Result<(), &'static str> {
        if self.seed > 65535
            || !(1..=Self::LIMIT).contains(&self.count)
            || !(0.0..=1.0).contains(&self.speed)
            || !(0.0..=20.0).contains(&self.drag)
            || !(0.0..=8.0).contains(&self.seconds)
            || !(0.0..=24.0).contains(&self.size)
            || !(0.0..=8.0).contains(&self.intensity)
            || !self.color.iter().all(|v| (0.0..=1.0).contains(v))
        {
            return Err("Use seed 0–65535, 1–4096 particles, unit speed and RGB, drag 0–20, time 0–8 s, size 0–24 px and intensity 0–8.");
        }
        if self.seconds > Self::seconds_limit(self.count) || self.size > Self::radius_limit(self.count) {
            return Err("Reduce time or radius for this count. Use at most 16,384 particle seconds and 1,179,648 squared radius units in total.");
        }
        Ok(())
    }

    /// Bake the three editable channels in the same units used by the renderer.
    pub fn motion(self, field: Option<&Field>) -> Result<[[f32; 3]; 65], &'static str> {
        self.validate()?;
        let mut curve = std::array::from_fn(|i| [i as f32 / 64.0; 3]);
        if let Some(field) = field {
            if field.nodes.contains(&Node::Position) {
                return Err("Drift fields accept normalized time only.");
            }
            field.prepare(65, 1)?.row(0, &mut curve)?;
        } else {
            for key in &mut curve {
                key[1] = 1.0;
                key[2] = 1.0;
            }
        }
        for [time, size, intensity] in &mut curve {
            *time *= self.seconds;
            *size *= self.size;
            *intensity *= self.intensity;
        }
        Ok(curve)
    }
}
