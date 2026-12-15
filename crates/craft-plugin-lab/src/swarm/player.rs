use super::{Particle, Swarm};
pub use craft_field::drift::Drift;

const HZ: u32 = 48;
const INTERVAL: u64 = 48;
const SLOTS: usize = 8;

/// One render lane. Snapshots hold at most 16,384 particles across eight one-second checkpoints.
#[derive(Default)]
pub struct Player {
    simulation: Option<Swarm>,
    snapshots: [Vec<Particle>; SLOTS],
}

/// Pixel coordinates of the full layer in a possibly cropped or expanded rendering buffer.
#[derive(Clone, Copy)]
pub struct Region {
    pub width: usize,
    pub origin: [f32; 2],
    pub extent: [f32; 2],
    pub scale: f32,
}

impl Player {
    fn sample(&mut self, p: Drift) -> Result<(&[Particle], f32), &'static str> {
        if self.simulation.as_ref().is_none_or(|s| s.seed != u64::from(p.seed) || s.count != p.count || s.strength != p.speed || s.drag != p.drag) {
            for snapshot in &mut self.snapshots {
                if snapshot.capacity() != p.count {
                    *snapshot = Vec::new();
                }
                snapshot.clear();
            }
            self.simulation = Some(Swarm::new(u64::from(p.seed), p.count, HZ, p.speed, p.drag).map_err(|_| "Invalid particle settings.")?);
        }
        let s = self.simulation.as_mut().ok_or("No particle state.")?;
        let (target, fraction) = s.step_for(f64::from(p.seconds)).map_err(|_| "Invalid sample time.")?;
        let completed = (target / INTERVAL) as usize;
        let checkpoint = self.snapshots[..completed].iter().rposition(|v| !v.is_empty());
        let step = checkpoint.map_or(0, |i| (i as u64 + 1) * INTERVAL);
        if target < s.step || s.step < step {
            if let Some(index) = checkpoint {
                s.particles.copy_from_slice(&self.snapshots[index]);
                s.step = step;
            } else {
                s.reset();
            }
        }
        while s.step < target {
            s.advance();
            if s.step.is_multiple_of(INTERVAL) {
                let slot = &mut self.snapshots[(s.step / INTERVAL - 1) as usize];
                if slot.is_empty() {
                    slot.try_reserve_exact(p.count).map_err(|_| "Particle checkpoint allocation failed.")?;
                    slot.extend_from_slice(&s.particles);
                }
            }
        }
        Ok((&s.particles, fraction / HZ as f32))
    }

    /// Add feathered lights to premultiplied pixels. Only touched samples cross the color adapter.
    pub fn draw(
        &mut self,
        settings: Drift,
        region: Region,
        pixels: &mut [[f32; 4]],
        decode: impl Fn([f32; 4]) -> [f32; 4],
        encode: impl Fn([f32; 4]) -> [f32; 4],
    ) -> Result<(), &'static str> {
        settings.validate()?;
        let Region { width, origin, extent, scale } = region;
        if width == 0
            || pixels.is_empty()
            || !pixels.len().is_multiple_of(width)
            || !scale.is_finite()
            || scale <= 0.0
            || !extent.iter().all(|s| (0.0..=1_000_000.0).contains(s))
            || !origin.iter().all(|v| v.abs() <= 1_000_000.0)
        {
            return Err("Invalid layer or pixel bounds.");
        }
        if settings.intensity == 0.0 || settings.size == 0.0 {
            return Ok(());
        }
        let height = pixels.len() / width;
        let (particles, dt) = self.sample(settings)?;
        let radius = (settings.size * scale).clamp(0.6, Drift::radius_limit(settings.count));
        let falloff = 1.0 / (radius * radius);
        for particle in particles {
            let axis = |c: usize| origin[c] + (particle.position[c] + dt * particle.velocity[c]).rem_euclid(1.0) * extent[c];
            let (cx, cy) = (axis(0), axis(1));
            let left = (cx - radius).floor() as usize;
            let right = ((cx + radius).ceil() as usize).min(width);
            if left >= right {
                continue;
            }
            for y in (cy - radius).floor() as usize..((cy + radius).ceil() as usize).min(height) {
                let d = y as f32 + 0.5 - cy;
                let row_term = 1.0 - d * d * falloff;
                let start = y * width;
                for (i, pixel) in pixels[start + left..start + right].iter_mut().enumerate() {
                    if pixel[3] <= 0.0 || pixel[3] > 1.0 || !pixel[3].is_finite() {
                        continue;
                    }
                    let dx = (left + i) as f32 + 0.5 - cx;
                    let weight = row_term - dx * dx * falloff;
                    if weight <= 0.0 {
                        continue;
                    }
                    let mut light = decode(*pixel);
                    let gain = weight * weight * settings.intensity * pixel[3];
                    for (channel, tint) in light[..3].iter_mut().zip(settings.color) {
                        *channel += tint * gain;
                    }
                    *pixel = encode(light);
                }
            }
        }
        Ok(())
    }
}
