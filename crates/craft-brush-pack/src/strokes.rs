//! Optional gesture settings for bound round brushes. Pack format 1 remains independent.
use crate::{Brush, MAX_DABS, MAX_MASK_SIDE, MAX_POINTS, Mask, Refusal, in_range};
use serde::{Deserialize, Serialize};

/// Additional settings for a complete gesture. Missing fields preserve preset dynamics.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default, deny_unknown_fields)]
pub struct StrokeStyle {
    /// Blend linear pressure towards quadratic (+1) or inverse quadratic (-1).
    pub pressure_curve: f32,
    /// Displacement along the pen tilt in current radii.
    pub tilt_offset: f32,
    /// Fraction of flow lost at full tilt.
    pub tilt_flow: f32,
    /// Optional replacement for the preset spacing in current radii.
    pub spacing: Option<f32>,
    /// Maximum independent displacement on each axis in current radii.
    pub scatter: f32,
    /// Replay key for per-dab scatter.
    pub seed: u32,
}

/// Document pixel position and normalized device channels. None means unavailable.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PenSample {
    pub x: f32,
    pub y: f32,
    pub pressure: Option<f32>,
    pub tilt: Option<[f32; 2]>,
}

impl StrokeStyle {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !in_range(self.pressure_curve, -1.0, 1.0) {
            return Err("pressure curve");
        }
        if !in_range(self.tilt_offset, 0.0, 1.0) || !in_range(self.tilt_flow, 0.0, 1.0) {
            return Err("tilt response");
        }
        if self.spacing.is_some_and(|s| !in_range(s, 0.05, 2.0)) {
            return Err("spacing");
        }
        if !in_range(self.scatter, 0.0, 1.0) {
            return Err("scatter");
        }
        Ok(())
    }

    /// Render into private storage. Origin is the top left of the target in document pixels.
    pub fn coverage_until(
        &self,
        brush: &Brush,
        width: usize,
        height: usize,
        strokes: &[Vec<PenSample>],
        origin: [f32; 2],
        mut cancelled: impl FnMut() -> bool,
    ) -> Result<Mask, Refusal> {
        check(&mut cancelled)?;
        self.validate().map_err(Refusal::Bounds)?;
        if !(1..=64).contains(&strokes.len()) || !origin.into_iter().all(f32::is_finite) {
            return Err(Refusal::Stroke("stroke count or origin"));
        }
        let mut mask = Mask::new(width, height)?;
        let mut remaining = 32_usize * 1024 * 1024;
        let mut ordinal = 0_u32;
        for stroke in strokes {
            check(&mut cancelled)?;
            if !(1..=MAX_POINTS).contains(&stroke.len()) {
                return Err(Refusal::Stroke("point count"));
            }
            let mut points = Vec::with_capacity(stroke.len());
            for sample in stroke {
                let p = self.point(brush, sample, origin)?;
                while let [.., a, b] = points.as_slice() {
                    if !redundant(*a, *b, p) {
                        break;
                    }
                    points.pop();
                }
                points.push(p);
            }
            let mut count = 0;
            let mut stamp = |[x, y, p, tx, ty]: Point| -> Result<f64, Refusal> {
                check(&mut cancelled)?;
                if count == MAX_DABS {
                    return Err(Refusal::TooManyDabs);
                }
                count += 1;
                let p = p as f32;
                let pressure = (p - self.pressure_curve * p * (1.0 - p)).clamp(0.0, 1.0);
                let mut dab = brush.dab_at(x as f32, y as f32, pressure);
                let side = 2 * dab.radius.ceil() as usize + 1;
                remaining = remaining
                    .checked_sub(side * side)
                    .ok_or(Refusal::Stroke("brush area budget exceeded"))?;
                let (tx, ty) = (tx as f32, ty as f32);
                let length = tx.hypot(ty);
                let scale = self.tilt_offset / length.max(1.0);
                dab.x += dab.radius * (scale * tx + self.scatter * noise(self.seed, ordinal * 2));
                dab.y +=
                    dab.radius * (scale * ty + self.scatter * noise(self.seed, ordinal * 2 + 1));
                dab.flow *= 1.0 - self.tilt_flow * length.min(1.0);
                ordinal += 1;
                mask.stamp(&dab, brush.0.hardness);
                Ok(f64::from(
                    (self.spacing.unwrap_or(brush.0.spacing) * dab.radius).max(0.25),
                ))
            };
            let mut next = stamp(points[0])?;
            for pair in points.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let length = (b[0] - a[0]).hypot(b[1] - a[1]);
                while next <= length {
                    next += stamp(interpolate(a, b, next / length))?;
                }
                next -= length;
            }
        }
        check(&mut cancelled)?;
        Ok(mask)
    }

    fn point(&self, brush: &Brush, sample: &PenSample, origin: [f32; 2]) -> Result<Point, Refusal> {
        let x = sample.x - origin[0];
        let y = sample.y - origin[1];
        let limit = MAX_MASK_SIDE as f32 * 2.0;
        if !in_range(x, -limit, limit) || !in_range(y, -limit, limit) {
            return Err(Refusal::Stroke("position"));
        }
        if sample.pressure.is_none()
            && (brush.0.pressure_size > 0.0
                || brush.0.pressure_flow > 0.0
                || self.pressure_curve != 0.0)
        {
            return Err(Refusal::Stroke("pressure required"));
        }
        if sample.tilt.is_none() && (self.tilt_offset > 0.0 || self.tilt_flow > 0.0) {
            return Err(Refusal::Stroke("tilt required"));
        }
        let p = sample.pressure.unwrap_or(1.0);
        let [tx, ty] = sample.tilt.unwrap_or_default();
        if !in_range(p, 0.0, 1.0) || !in_range(tx, -1.0, 1.0) || !in_range(ty, -1.0, 1.0) {
            return Err(Refusal::Stroke("pressure or tilt"));
        }
        Ok([x, y, p, tx, ty].map(f64::from))
    }
}

type Point = [f64; 5];

fn interpolate(a: Point, b: Point, t: f64) -> Point {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn redundant(a: Point, b: Point, c: Point) -> bool {
    let axis = usize::from((c[1] - a[1]).abs() > (c[0] - a[0]).abs());
    if a[axis] == c[axis] {
        return a == b;
    }
    let t = (b[axis] - a[axis]) / (c[axis] - a[axis]);
    (0.0..=1.0).contains(&t) && interpolate(a, c, t).map(|v| v as f32) == b.map(|v| v as f32)
}

fn noise(seed: u32, index: u32) -> f32 {
    let mut x = seed.wrapping_add(index.wrapping_mul(0x9e37_79b9));
    x = (x ^ (x >> 16)).wrapping_mul(0x7feb_352d);
    x = (x ^ (x >> 15)).wrapping_mul(0x846c_a68b);
    ((x ^ (x >> 16)) >> 8) as f32 / 8_388_608.0 - 1.0
}

fn check(cancelled: &mut impl FnMut() -> bool) -> Result<(), Refusal> {
    if cancelled() {
        Err(Refusal::Stroke("cancelled"))
    } else {
        Ok(())
    }
}

impl Mask {
    /// Exact nonzero runs as (local row, first column, coverage bytes), in scan order.
    pub fn damage_runs(&self) -> impl Iterator<Item = (usize, usize, &[u8])> {
        (0..self.height())
            .filter_map(|y| self.painted_span(y).map(|span| (y, span)))
            .flat_map(move |(y, span)| {
                let base = y * self.width();
                let row = &self.data()[base + span.start..base + span.end];
                let mut x = span.start;
                row.split(|&v| v == 0).filter_map(move |run| {
                    let start = x;
                    x += run.len() + 1;
                    (!run.is_empty()).then_some((y, start, run))
                })
            })
    }
}

#[cfg(test)]
mod tests;
