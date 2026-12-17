//! Stateless motion between two aligned, adjacent associated linear RGBA frames.
pub use crate::frames::Pixel;
use serde::{Deserialize, Serialize};

const ERROR_LIMIT: f32 = 0.12;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Flow {
    /// Integer search radius in pixels per axis.
    pub radius: u8,
    /// Fraction from current to adjacent.
    pub time: f32,
    /// Width of a centered spatial exposure in frame intervals.
    pub shutter: f32,
    /// Minimum displacement in pixels for blur only.
    pub min_speed: f32,
}

impl Default for Flow {
    fn default() -> Self {
        Self { radius: 4, time: 0.5, shutter: 0.0, min_speed: 1.0 }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Plan {
    settings: Flow,
    width: usize,
    height: usize,
    blocks: usize,
    tile: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    pub dx: i32,
    pub dy: i32,
    pub confidence: f32,
}

pub struct Pair<'a> {
    plan: Plan,
    current: &'a [Pixel],
    adjacent: &'a [Pixel],
    forward: Vec<Motion>,
    backward: Vec<Motion>,
    cut: bool,
}

impl Flow {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !(1..=8).contains(&self.radius)
            || !(0.0..=1.0).contains(&self.time)
            || !(0.0..=1.0).contains(&self.shutter)
            || !(0.0..=12.0).contains(&self.min_speed)
        {
            return Err("Invalid flow radius, time, shutter or minimum speed.");
        }
        Ok(())
    }

    pub fn plan(&self, width: usize, height: usize) -> Result<Plan, &'static str> {
        self.validate()?;
        if !(1..=16384).contains(&width) || !(1..=16384).contains(&height) || width * height > 16_777_216 {
            return Err("Invalid flow frame extent.");
        }
        let tile = if width.max(height) <= 128 { 8 } else { 16 };
        let blocks = width.div_ceil(tile) * height.div_ceil(tile);
        let side = 2 * usize::from(self.radius) + 1;
        if blocks * 32 * side * side > 320_000_000 {
            return Err("Flow search budget exceeded. Reduce the radius or frame size.");
        }
        Ok(Plan { settings: *self, width, height, blocks, tile })
    }

    pub fn render(
        &self,
        width: usize,
        height: usize,
        current: &[Pixel],
        adjacent: &[Pixel],
        stop: &dyn Fn() -> bool,
    ) -> Result<Vec<Pixel>, &'static str> {
        self.plan(width, height)?.estimate(current, adjacent, stop)?.render(stop)
    }
}

fn check(stop: &dyn Fn() -> bool) -> Result<(), &'static str> {
    if stop() { Err("Flow cancelled.") } else { Ok(()) }
}

fn buffer<T>(count: usize) -> Result<Vec<T>, &'static str> {
    let mut v = Vec::new();
    v.try_reserve_exact(count).map_err(|_| "Flow allocation failed.")?;
    Ok(v)
}

// Include coverage and every colour channel. A single HDR outlier cannot
// dominate the entire block or trigger a cut by itself in a large frame.
fn error(a: Pixel, b: Pixel) -> f32 {
    (a[0] - b[0]).abs().max((a[1] - b[1]).abs()).max((a[2] - b[2]).abs()).max((a[3] - b[3]).abs()).min(1.0)
}

impl Plan {
    /// Requested vector storage, excluding the returned frame and borrowed inputs.
    pub fn scratch_bytes(&self) -> usize {
        2 * self.blocks * size_of::<Motion>()
    }

    pub fn output_bytes(&self) -> usize {
        self.width * self.height * size_of::<Pixel>()
    }

    fn block(&self, x: usize, y: usize) -> usize {
        (y / self.tile) * self.width.div_ceil(self.tile) + x / self.tile
    }

    pub fn estimate<'a>(&self, current: &'a [Pixel], adjacent: &'a [Pixel], stop: &dyn Fn() -> bool) -> Result<Pair<'a>, &'static str> {
        check(stop)?;
        for frame in [current, adjacent] {
            if frame.len() != self.width * self.height {
                return Err("Flow frame size mismatch.");
            }
            for chunk in frame.chunks(1024) {
                check(stop)?;
                for p in chunk {
                    if !(0.0..=1.0).contains(&p[3]) || p[..3].iter().any(|v| !(-65504.0..=65504.0).contains(v) || (p[3] == 0.0 && *v != 0.0)) {
                        return Err("Invalid flow pixel.");
                    }
                }
            }
        }
        let (forward, a) = self.search(current, adjacent, stop)?;
        let (backward, b) = self.search(adjacent, current, stop)?;
        check(stop)?;
        Ok(Pair { plan: *self, current, adjacent, forward, backward, cut: a + b > current.len() })
    }

    fn search(&self, from: &[Pixel], to: &[Pixel], stop: &dyn Fn() -> bool) -> Result<(Vec<Motion>, usize), &'static str> {
        let mut field = buffer(self.blocks)?;
        let mut misses = 0;
        let r = i32::from(self.settings.radius);
        for y in (0..self.height).step_by(self.tile) {
            for x in (0..self.width).step_by(self.tile) {
                check(stop)?;
                let w = self.tile.min(self.width - x);
                let h = self.tile.min(self.height - y);
                let mut best = f32::INFINITY;
                let mut second = f32::INFINITY;
                let mut vector = Motion { dx: 0, dy: 0, confidence: 0.0 };
                // Only compare complete footprints. Equal scores prefer shorter
                // displacement, then row-major candidate order.
                for dy in (-r).max(-(y as i32))..=r.min((self.height - y - h) as i32) {
                    for dx in (-r).max(-(x as i32))..=r.min((self.width - x - w) as i32) {
                        let offset = dy * self.width as i32 + dx;
                        let mut score = 0.0;
                        for j in 0..4 {
                            let row = y + (2 * j + 1) * h / 8;
                            for i in 0..4 {
                                let k = row * self.width + x + (2 * i + 1) * w / 8;
                                score += error(from[k], to[(k as i32 + offset) as usize]);
                            }
                        }
                        if score < best || (score == best && dx * dx + dy * dy < vector.dx * vector.dx + vector.dy * vector.dy) {
                            second = best;
                            best = score;
                            vector.dx = dx;
                            vector.dy = dy;
                        } else {
                            second = second.min(score);
                        }
                    }
                }
                // Verify the sparse winner over every pixel, including partial tiles.
                let offset = vector.dy * self.width as i32 + vector.dx;
                let mut sum = 0.0;
                for row in y..y + h {
                    for col in x..x + w {
                        let k = row * self.width + col;
                        let e = error(from[k], to[(k as i32 + offset) as usize]);
                        sum += e;
                        misses += usize::from(e > ERROR_LIMIT);
                    }
                }
                let quality = (1.0 - sum / ((w * h) as f32 * ERROR_LIMIT)).max(0.0);
                vector.confidence = quality * ((second - best) / 0.32).min(1.0);
                field.push(vector);
            }
        }
        Ok((field, misses))
    }
}

impl Pair<'_> {
    pub fn is_cut(&self) -> bool {
        self.cut
    }

    /// Current-to-adjacent vector and corresponding adjacent pixel.
    /// Missing for cuts, ambiguous matches, occlusions and invalid coordinates.
    pub fn donor(&self, x: usize, y: usize) -> Option<(Motion, Pixel)> {
        let p = self.plan;
        if self.cut || x >= p.width || y >= p.height {
            return None;
        }
        let mut m = self.forward[p.block(x, y)];
        let tx = (x as i32 + m.dx) as usize;
        let ty = (y as i32 + m.dy) as usize;
        let back = self.backward[p.block(tx, ty)];
        if back.dx != -m.dx || back.dy != -m.dy {
            return None;
        }
        let pixel = self.adjacent[ty * p.width + tx];
        let e = error(self.current[y * p.width + x], pixel);
        m.confidence = m.confidence.min(back.confidence) * (1.0 - e / ERROR_LIMIT);
        (m.confidence > 0.0).then_some((m, pixel))
    }

    pub fn render(&self, stop: &dyn Fn() -> bool) -> Result<Vec<Pixel>, &'static str> {
        check(stop)?;
        let mut out = buffer(self.current.len())?;
        for i in 0..self.current.len() {
            if i % 512 == 0 {
                check(stop)?;
            }
            out.push(self.pixel(i % self.plan.width, i / self.plan.width));
        }
        check(stop)?;
        Ok(out)
    }

    fn pixel(&self, x: usize, y: usize) -> Pixel {
        let p = self.plan;
        let Flow { time, shutter, min_speed, .. } = p.settings;
        let i = y * p.width + x;
        let near = if time <= 0.5 { self.current[i] } else { self.adjacent[i] };
        if self.cut || (shutter == 0.0 && (time == 0.0 || time == 1.0)) {
            return near;
        }
        let block = p.block(x, y);
        let (dx, dy) = if time <= 0.5 {
            let m = self.forward[block];
            (m.dx, m.dy)
        } else {
            let m = self.backward[block];
            (-m.dx, -m.dy)
        };
        let vx = dx as f32;
        let vy = dy as f32;
        let ax = x as f32 - time * vx;
        let ay = y as f32 - time * vy;
        if !p.inside(ax, ay) || !p.inside(ax + vx, ay + vy) {
            return near;
        }
        let Some((m, _)) = self.donor(ax.round() as usize, ay.round() as usize) else {
            return near;
        };
        if (dx, dy) != (m.dx, m.dy) {
            return near;
        }
        let warped = |s: f32| {
            let a = p.sample(self.current, ax + s * vx, ay + s * vy);
            let b = p.sample(self.adjacent, ax + (1.0 + s) * vx, ay + (1.0 + s) * vy);
            (mix(a, b, time), error(a, b))
        };
        let (center, e) = warped(0.0);
        if e >= ERROR_LIMIT {
            return near;
        }
        let mut result = center;
        if shutter > 0.0 && (dx != 0 || dy != 0) && vx * vx + vy * vy >= min_speed * min_speed {
            let mut count = 1.0;
            for tap in [-4, -3, -2, -1, 1, 2, 3, 4] {
                let s = shutter * tap as f32 / 8.0;
                let u = ax + s * vx;
                let v = ay + s * vy;
                if !p.inside(u, v) || !p.inside(u + vx, v + vy) {
                    continue;
                }
                let Some((other, _)) = self.donor(u.round() as usize, v.round() as usize) else {
                    continue;
                };
                if (other.dx, other.dy) != (dx, dy) {
                    continue;
                }
                let (sample, residual) = warped(s);
                if residual < ERROR_LIMIT {
                    count += 1.0;
                    result = mix(result, sample, 1.0 / count);
                }
            }
        }
        mix(near, result, m.confidence)
    }
}

impl Plan {
    fn inside(&self, x: f32, y: f32) -> bool {
        (0.0..=(self.width - 1) as f32).contains(&x) && (0.0..=(self.height - 1) as f32).contains(&y)
    }

    fn sample(&self, pixels: &[Pixel], x: f32, y: f32) -> Pixel {
        let x = x.clamp(0.0, (self.width - 1) as f32);
        let y = y.clamp(0.0, (self.height - 1) as f32);
        let x0 = x as usize;
        let y0 = y as usize;
        let row = |j: usize| {
            let start = j * self.width;
            mix(pixels[start + x0], pixels[start + (x0 + 1).min(self.width - 1)], x - x0 as f32)
        };
        mix(row(y0), row((y0 + 1).min(self.height - 1)), y - y0 as f32)
    }
}

fn mix(a: Pixel, b: Pixel, t: f32) -> Pixel {
    if t == 0.0 || a == b {
        return a;
    }
    if t == 1.0 {
        return b;
    }
    std::array::from_fn(|i| a[i] * (1.0 - t) + b[i] * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn chart(shift: i32) -> Vec<Pixel> {
        (0..48 * 24)
            .map(|i| {
                let x = i % 48 - shift;
                let y = i / 48;
                [x as f32 / 8.0, y as f32 / 8.0, if x == 18 { 3.0 } else { -0.5 }, 0.5]
            })
            .collect()
    }

    #[test]
    fn moving_hdr_line_is_warped_and_blurred_only_above_speed_threshold() {
        let a = chart(0);
        let b = chart(2);
        let settings = Flow::default();
        let pair = settings.plan(48, 24).unwrap().estimate(&a, &b, &|| false).unwrap();
        assert!(!pair.is_cut());
        let (m, donor) = pair.donor(18, 12).unwrap();
        assert_eq!((m.dx, m.dy), (2, 0));
        assert_eq!(donor, a[12 * 48 + 18]);
        let render = |f: Flow| f.render(48, 24, &a, &b, &|| false).unwrap();
        let middle = render(settings);
        let i = 12 * 48 + 19;
        assert_eq!(middle[i], donor);
        let blur = Flow { shutter: 1.0, ..settings };
        let blurred = render(blur);
        assert!(blurred[i][2] < middle[i][2] && blurred[i - 1][2] > middle[i - 1][2]);
        assert_eq!(blurred[i][3], donor[3]);
        assert_eq!(render(Flow { min_speed: 3.0, ..blur }), middle);
        assert_eq!(render(Flow { time: 0.0, ..settings }), a);
        assert_eq!(render(Flow { time: 1.0, ..settings }), b);
    }

    #[test]
    fn local_occlusion_and_failed_round_trip_withhold_donors() {
        let a = chart(0);
        let mut b = chart(2);
        b[12 * 48 + 20] = [0.0; 4];
        let plan = Flow::default().plan(48, 24).unwrap();
        let mut pair = plan.estimate(&a, &b, &|| false).unwrap();
        assert!(!pair.is_cut());
        assert!(pair.donor(18, 12).is_none());
        assert!(pair.donor(19, 12).is_some());
        pair.backward[plan.block(21, 12)].dy += 1;
        assert!(pair.donor(19, 12).is_none());
        assert!(pair.donor(usize::MAX, 12).is_none());
    }

    #[test]
    fn chromatic_cut_holds_nearest_and_flat_ties_never_invent_motion() {
        let a = vec![[1.0, 0.0, 0.0, 1.0]; 33 * 17];
        let b = vec![[0.0, 1.0, 0.0, 1.0]; 33 * 17];
        let plan = Flow { time: 0.75, shutter: 1.0, ..Flow::default() }.plan(33, 17).unwrap();
        let pair = plan.estimate(&a, &b, &|| false).unwrap();
        assert!(pair.is_cut());
        assert!(pair.donor(8, 8).is_none());
        assert_eq!(pair.render(&|| false).unwrap(), b);
        let flat = plan.estimate(&a, &a, &|| false).unwrap();
        assert!(!flat.is_cut());
        assert!(flat.donor(8, 8).is_none());
        assert_eq!(flat.render(&|| false).unwrap(), a);
    }

    #[test]
    fn bad_inputs_and_interrupted_work_never_return_partial_results() {
        let f = Flow::default();
        assert!(Flow { time: f32::NAN, ..f }.validate().is_err());
        assert!(f.plan(usize::MAX, 1).is_err());
        assert!(Flow { radius: 8, ..f }.plan(4096, 4096).is_err());
        let plan = f.plan(48, 24).unwrap();
        let a = chart(0);
        assert!(plan.estimate(&a, &a[1..], &|| false).is_err());
        let mut bad = a.clone();
        bad[0][3] = 0.0;
        assert!(plan.estimate(&a, &bad, &|| false).is_err());
        let calls = Cell::new(0);
        let cancel = || {
            calls.set(calls.get() + 1);
            calls.get() > 8
        };
        assert!(plan.estimate(&a, &a, &cancel).is_err());
        let pair = plan.estimate(&a, &a, &|| false).unwrap();
        calls.set(6);
        assert!(pair.render(&cancel).is_err());
    }
}
