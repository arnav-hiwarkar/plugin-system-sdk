use crate::{Appearance, Field, Node};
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
    pub const LIMIT: u8 = 24;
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
            return Err("Use 1–24 solids, size 0.005–0.5, twist within ±720 degrees and unit colors, material and spans.");
        }
        Ok(())
    }

    /// Source repeats the instance fraction in each component. Outputs can also modulate the
    /// ramp color and size, and add up to half a turn to the pitch and roll of each instance.
    pub fn instances(&self, field: Option<&Field>) -> Result<Vec<Instance>, &'static str> {
        self.validate()?;
        let count = usize::from(self.count);
        let mut styles = [Appearance { tint: [1.0; 3], shape: [1.0, 0.5, 0.5] }; Self::LIMIT as usize];
        let mut points = [[0.0; 3]; Self::LIMIT as usize];
        let points = &mut points[..count];
        let fraction = |i: usize| if count == 1 { 0.5 } else { i as f32 / (count - 1) as f32 };
        if let Some(program) = field {
            if program.nodes.contains(&Node::Position) {
                return Err("Formation uses the instance fraction, not pixel positions.");
            }
            for (i, p) in points.iter_mut().enumerate() {
                *p = [fraction(i); 3];
            }
            if program.has_outputs() {
                program.series(points, &mut styles[..count])?;
            } else {
                program.prepare(count, 1)?.row(0, points)?;
            }
        } else {
            for (i, p) in points.iter_mut().enumerate() {
                let angle = std::f32::consts::TAU * i as f32 / count as f32;
                *p = if count == 1 { [0.5; 3] } else { [0.5 + 0.5 * angle.cos(), 0.5 + 0.5 * angle.sin(), 0.5 + 0.5 * (angle * 2.0).sin()] };
            }
        }
        Ok(points
            .iter()
            .enumerate()
            .map(|(i, &[x, y, z])| {
                let t = fraction(i);
                let Appearance { tint, shape: [scale, pitch, roll] } = styles[i];
                Instance {
                    center: [(x - 0.5) * self.spread, (y - 0.5) * self.spread, (z - 0.5) * self.depth],
                    angles: [15.0 + 360.0 * (pitch - 0.5), self.twist * t, self.twist * t * 0.5 + 360.0 * (roll - 0.5)],
                    size: (self.size * scale).max(0.005),
                    color: std::array::from_fn(|c| tint[c] * (self.start[c] + (self.end[c] - self.start[c]) * t)),
                }
            })
            .collect())
    }
}
