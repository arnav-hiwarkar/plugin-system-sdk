use crate::{Appearance, Field};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Solid {
    Cube,
    Sphere,
    Cylinder,
    Cone,
}

impl Solid {
    pub const ALL: [Self; 4] = [Self::Cube, Self::Sphere, Self::Cylinder, Self::Cone];
}

/// A bounded list of solid instances. All distances are fractions of the shorter side.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Formation {
    pub shape: Solid,
    pub count: u8,
    pub size: f32,
    pub spread: f32,
    pub depth: f32,
    pub twist: f32,
    pub start: [f32; 3],
    pub end: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
}

/// Center-relative displacement, Euler angles in degrees, full size and base color.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Instance {
    pub center: [f32; 3],
    pub angles: [f32; 3],
    pub size: f32,
    pub color: [f32; 3],
}

impl Default for Formation {
    fn default() -> Self {
        Self {
            shape: Solid::Cube,
            count: 12,
            size: 0.105,
            spread: 0.68,
            depth: 0.3,
            twist: 180.0,
            start: [0.05, 0.72, 0.95],
            end: [1.0, 0.32, 0.08],
            metallic: 0.25,
            roughness: 0.4,
        }
    }
}

impl Formation {
    pub const LEGACY_LIMIT: u8 = 24;
    pub const LIMIT: u8 = 96;
    pub const MOTION_LIMIT: u8 = 48;
    pub fn admit_motion(self, animated: bool) -> Result<(), &'static str> {
        self.validate()?;
        if animated && self.count > Self::MOTION_LIMIT {
            return Err("Use at most 48 moving solids across 33 poses, or choose a static formation.");
        }
        Ok(())
    }
    pub fn validate(&self) -> Result<(), &'static str> {
        if !(1..=Self::LIMIT).contains(&self.count)
            || !(0.005..=0.5).contains(&self.size)
            || !(-720.0..=720.0).contains(&self.twist)
            || !self
                .start
                .into_iter()
                .chain(self.end)
                .chain([self.spread, self.depth, self.metallic, self.roughness])
                .all(|v| (0.0..=1.0).contains(&v))
        {
            return Err("Use 1–96 solids, size 0.005–0.5, twist within ±720 degrees and unit colors, material and spans.");
        }
        Ok(())
    }

    /// Source repeats the instance fraction in each component. Outputs can also modulate the
    /// ramp color and size, and add up to half a turn to the pitch and roll of each instance.
    pub fn instances(&self, field: Option<&Field>) -> Result<Vec<Instance>, &'static str> {
        if field.is_some_and(Field::uses_time) {
            return Err("Choose an animation time or request the whole motion.");
        }
        self.at(field, 0.0)
    }

    pub const SAMPLES: usize = 33;

    /// Evaluate a single pose, for example at an author-selected instant.
    pub fn at(&self, field: Option<&Field>, time: f32) -> Result<Vec<Instance>, &'static str> {
        if !(0.0..=1.0).contains(&time) {
            return Err("Choose a time between zero and one.");
        }
        self.sample(field, &[time])
    }

    /// One static row or 33 evenly spaced rows from the start to the last visible frame.
    /// Each row holds count objects in stable order, so chunks_exact(count) yields the poses.
    pub fn keyframes(&self, field: Option<&Field>) -> Result<Vec<Instance>, &'static str> {
        if !field.is_some_and(Field::uses_time) {
            return self.instances(field);
        }
        let times: [f32; Self::SAMPLES] = std::array::from_fn(|i| i as f32 / (Self::SAMPLES - 1) as f32);
        self.sample(field, &times)
    }

    fn sample(&self, field: Option<&Field>, times: &[f32]) -> Result<Vec<Instance>, &'static str> {
        self.admit_motion(field.is_some_and(Field::uses_time))?;
        let count = usize::from(self.count);
        let mut styles = [Appearance { tint: [1.0; 3], shape: [1.0, 0.5, 0.5] }; Self::LIMIT as usize];
        let mut points = [[0.0; 3]; Self::LIMIT as usize];
        let points = &mut points[..count];
        let fraction = |i: usize| if count == 1 { 0.5 } else { i as f32 / (count - 1) as f32 };
        let mut timeline = field.map(|f| f.timeline(count, times.len())).transpose()?;
        let multiple = field.is_some_and(Field::has_outputs);
        let mut poses = Vec::with_capacity(count * times.len());
        for (frame, &time) in times.iter().enumerate() {
            if let Some(program) = timeline.as_mut() {
                for (i, p) in points.iter_mut().enumerate() {
                    *p = [fraction(i); 3];
                }
                program.sample(frame, time, points, multiple.then_some(&mut styles[..count]))?;
            } else {
                for (i, p) in points.iter_mut().enumerate() {
                    let angle = std::f32::consts::TAU * i as f32 / count as f32;
                    *p = if count == 1 { [0.5; 3] } else { [0.5 + 0.5 * angle.cos(), 0.5 + 0.5 * angle.sin(), 0.5 + 0.5 * (angle * 2.0).sin()] };
                }
            }
            poses.extend(points.iter().enumerate().map(|(i, &[x, y, z])| {
                let t = fraction(i);
                let Appearance { tint, shape: [scale, pitch, roll] } = styles[i];
                Instance {
                    center: [(x - 0.5) * self.spread, (y - 0.5) * self.spread, (z - 0.5) * self.depth],
                    angles: [15.0 + 360.0 * (pitch - 0.5), self.twist * t, self.twist * t * 0.5 + 360.0 * (roll - 0.5)],
                    size: (self.size * scale).max(0.005),
                    color: std::array::from_fn(|c| tint[c] * (self.start[c] + (self.end[c] - self.start[c]) * t)),
                }
            }));
        }
        Ok(poses)
    }
}
