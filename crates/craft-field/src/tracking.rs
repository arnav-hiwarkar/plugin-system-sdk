//! CPU translation tracking on a fixed, host-authorized luma crop.
//! Coordinates are pixel centers from the crop's top left, positive down and right.

const HALF: i32 = 5;
const SIDE: usize = (2 * HALF + 1) as usize;
const AREA: usize = SIDE * SIDE;
const MAX_RADIUS: i32 = 16;
const GRID: usize = (2 * MAX_RADIUS + 1) as usize;
pub const MAX_STEPS: usize = 512;
pub type Point = [f32; 2];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    InvalidPlane,
    ChangedExtent,
    InvalidRadius,
    OutsideCrop,
    LowContrast,
    NeedsAnchor,
    BudgetExceeded,
}

/// Tightly packed row-major luma. The caller owns the bytes for this call only.
#[derive(Clone, Copy)]
pub struct Plane<'a> {
    size: [i32; 2],
    data: &'a [u8],
}

impl<'a> Plane<'a> {
    pub fn new(width: usize, height: usize, data: &'a [u8]) -> Result<Self, Error> {
        if ![width, height].into_iter().all(|n| (SIDE..=16384).contains(&n)) || width * height != data.len() {
            return Err(Error::InvalidPlane);
        }
        Ok(Self { size: [width as i32, height as i32], data })
    }

    fn patch(self, [x, y]: [i32; 2]) -> Option<[u8; AREA]> {
        let [w, h] = self.size;
        if !(HALF..w - HALF).contains(&x) || !(HALF..h - HALF).contains(&y) {
            return None;
        }
        let mut pixels = [0; AREA];
        for (row, dst) in pixels.as_chunks_mut::<SIDE>().0.iter_mut().enumerate() {
            let start = ((y - HALF + row as i32) * w + x - HALF) as usize;
            dst.copy_from_slice(&self.data[start..start + SIDE]);
        }
        Some(pixels)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Evidence {
    Manual,
    Matched { confidence: f32 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    pub reference: Point,
    pub measured: Point,
    pub evidence: Evidence,
}

impl Sample {
    /// Apply an interpolated artist offset in reference pixels without changing the solve.
    pub fn placement(self, offset: Point) -> Option<Point> {
        let p = std::array::from_fn(|i| self.measured[i] + offset[i]);
        p.iter().all(|v| v.is_finite()).then_some(p)
    }

    /// Forward translation to apply to the current frame to hold the corrected point still.
    pub fn stabilization(self, offset: Point) -> Option<Point> {
        let [x, y] = self.placement(offset)?;
        let shift = [self.reference[0] - x, self.reference[1] - y];
        shift.iter().all(|v| v.is_finite()).then_some(shift)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Outcome {
    Tracked(Sample),
    Lost { confidence: f32 },
}

/// One user-selected 11×11 region. Stores only its last manual template.
pub struct Tracker {
    size: [i32; 2],
    reference: Point,
    center: [i32; 2],
    template: [u8; AREA],
    radius: i32,
    remaining: usize,
    lost: bool,
}

fn energy(sum: i64, squares: i64) -> i64 {
    squares * AREA as i64 - sum * sum
}

// Zero-mean normalized correlation. Reject patches below four luma levels RMS contrast.
fn correlation(a: &[u8; AREA], b: &[u8; AREA]) -> Option<f32> {
    let (mut x, mut y, mut xx, mut yy, mut xy) = (0, 0, 0, 0, 0);
    for (&u, &v) in a.iter().zip(b) {
        let (u, v) = (i64::from(u), i64::from(v));
        x += u;
        y += v;
        xx += u * u;
        yy += v * v;
        xy += u * v;
    }
    let (aa, bb) = (energy(x, xx), energy(y, yy));
    if aa.min(bb) < (4 * AREA as i64).pow(2) {
        return None;
    }
    Some(((xy * AREA as i64 - x * y) as f64 / ((aa as f64) * (bb as f64)).sqrt()) as f32)
}

impl Tracker {
    pub fn start(plane: Plane<'_>, center: [i32; 2], radius: i32) -> Result<(Self, Sample), Error> {
        if !(1..=MAX_RADIUS).contains(&radius) {
            return Err(Error::InvalidRadius);
        }
        let mut tracker =
            Self { size: plane.size, reference: center.map(|v| v as f32), center, template: [0; AREA], radius, remaining: MAX_STEPS, lost: false };
        let sample = tracker.reanchor(plane, center)?;
        Ok((tracker, sample))
    }

    /// Replace the template at a reviewed frame. Keep the original stabilization origin.
    pub fn reanchor(&mut self, plane: Plane<'_>, center: [i32; 2]) -> Result<Sample, Error> {
        if self.size != plane.size {
            return Err(Error::ChangedExtent);
        }
        let template = plane.patch(center).ok_or(Error::OutsideCrop)?;
        correlation(&template, &template).ok_or(Error::LowContrast)?;
        self.template = template;
        self.center = center;
        self.lost = false;
        Ok(self.sample([0.0; 2], Evidence::Manual))
    }

    fn sample(&self, delta: Point, evidence: Evidence) -> Sample {
        Sample { reference: self.reference, measured: std::array::from_fn(|i| self.center[i] as f32 + delta[i]), evidence }
    }

    /// Supply the next authorized frame in solve order. Lost frames have no position.
    pub fn advance(&mut self, plane: Plane<'_>) -> Result<Outcome, Error> {
        if self.size != plane.size {
            return Err(Error::ChangedExtent);
        }
        if self.lost {
            return Err(Error::NeedsAnchor);
        }
        self.remaining = self.remaining.checked_sub(1).ok_or(Error::BudgetExceeded)?;
        let r = self.radius;
        let mut scores = [[-2.0_f32; GRID]; GRID];
        let mut best = -2.0;
        let (mut bx, mut by) = (0, 0);
        for dy in -r..=r {
            for dx in -r..=r {
                let Some(patch) = plane.patch([self.center[0] + dx, self.center[1] + dy]) else {
                    continue;
                };
                let Some(score) = correlation(&self.template, &patch) else {
                    continue;
                };
                scores[(dy + r) as usize][(dx + r) as usize] = score;
                if score > best {
                    best = score;
                    (bx, by) = (dx, dy);
                }
            }
        }
        // Allow a smooth local peak but reject competing copies of the feature.
        let mut rival = -2.0_f32;
        for dy in -r..=r {
            for dx in -r..=r {
                let distance = (dx - bx).abs().max((dy - by).abs());
                if distance > 1 || (distance == 1 && scores[(dy + r) as usize][(dx + r) as usize] == best) {
                    rival = rival.max(scores[(dy + r) as usize][(dx + r) as usize]);
                }
            }
        }
        let confidence = best.min((best - rival) * 5.0).clamp(0.0, 1.0);
        if confidence < 0.75 {
            self.lost = true;
            return Ok(Outcome::Lost { confidence });
        }
        // Fit a parabola only between valid neighbors. Never extrapolate across a crop edge.
        let refine = |dx, dy| {
            let at = |x: i32, y: i32| {
                if x.abs() > r || y.abs() > r { -2.0 } else { scores[(y + r) as usize][(x + r) as usize] }
            };
            let a = at(bx - dx, by - dy);
            let b = at(bx + dx, by + dy);
            let curvature = 2.0 * best - a - b;
            if a < -1.0 || b < -1.0 || curvature <= 1e-6 || best == 1.0 { 0.0 } else { ((b - a) * 0.5 / curvature).clamp(-0.5, 0.5) }
        };
        self.center[0] += bx;
        self.center[1] += by;
        Ok(Outcome::Tracked(self.sample([refine(1, 0), refine(0, 1)], Evidence::Matched { confidence })))
    }
}

/// Collect four independent tracks in clockwise screen order. Reject gaps, folds and
/// nearly collinear corners. The host must still condition and validate its perspective fit.
pub fn corners(samples: [Outcome; 4], offsets: [Point; 4]) -> Option<[Point; 4]> {
    let mut quad = [[0.0; 2]; 4];
    for (i, sample) in samples.into_iter().enumerate() {
        let Outcome::Tracked(s) = sample else {
            return None;
        };
        quad[i] = s.placement(offsets[i])?;
    }
    for i in 0..4 {
        let [x, y] = quad[i];
        let [u, v] = quad[(i + 1) % 4];
        let [a, b] = quad[(i + 2) % 4];
        let cross = (u - x) * (b - y) - (v - y) * (a - x);
        if !cross.is_finite() || cross < 1.0 {
            return None;
        }
    }
    Some(quad)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plane(data: &[u8]) -> Plane<'_> {
        Plane::new(48, 32, data).unwrap()
    }

    fn stamp(data: &mut [u8], x: usize, y: usize, bias: u8) {
        for j in 0..11 {
            for i in 0..11 {
                data[(y + j - 5) * 48 + x + i - 5] = ((i * 73 + j * 31 + i * j * 17) % 181) as u8 + bias;
            }
        }
    }

    #[test]
    fn follows_brightness_shift_and_keeps_corrections_out_of_the_solve() {
        let mut data = [0; 48 * 32];
        stamp(&mut data, 20, 16, 0);
        let (mut tracker, _) = Tracker::start(plane(&data), [20, 16], 6).unwrap();
        data.fill(0);
        stamp(&mut data, 24, 13, 30);
        let Outcome::Tracked(sample) = tracker.advance(plane(&data)).unwrap() else { panic!() };
        assert_eq!(sample.measured, [24.0, 13.0]);
        assert_eq!(sample.stabilization([1.5, -1.0]), Some([-5.5, 4.0]));
        assert_eq!(sample.placement([0.0; 2]), Some([24.0, 13.0]));
        assert!(sample.placement([f32::NAN, 0.0]).is_none());
        assert_eq!(tracker.advance(plane(&data)), Ok(Outcome::Tracked(sample)));
    }

    #[test]
    fn repeated_features_and_occlusion_require_an_explicit_recovery() {
        let mut data = [0; 48 * 32];
        stamp(&mut data, 16, 16, 0);
        let (mut tracker, _) = Tracker::start(plane(&data), [16, 16], 16).unwrap();
        stamp(&mut data, 30, 16, 0);
        assert!(matches!(tracker.advance(plane(&data)), Ok(Outcome::Lost { .. })));
        assert_eq!(tracker.advance(plane(&data)), Err(Error::NeedsAnchor));
        let manual = tracker.reanchor(plane(&data), [30, 16]).unwrap();
        assert_eq!(manual.stabilization([0.0; 2]), Some([-14.0, 0.0]));
        data.fill(0);
        assert!(matches!(tracker.advance(plane(&data)), Ok(Outcome::Lost { .. })));
        assert_eq!(tracker.reanchor(plane(&data), [16, 16]), Err(Error::LowContrast));
        assert_eq!(tracker.advance(plane(&data)), Err(Error::NeedsAnchor));
    }

    #[test]
    fn checks_crop_edges_and_preserves_the_search_budget() {
        assert!(Plane::new(usize::MAX, 32, &[]).is_err());
        assert!(Plane::new(48, 32, &[0; 48 * 32 - 1]).is_err());
        let mut data = [0; 48 * 32];
        stamp(&mut data, 5, 5, 0);
        assert!(matches!(Tracker::start(plane(&data), [i32::MIN, 5], 1), Err(Error::OutsideCrop)));
        assert!(matches!(Tracker::start(plane(&data), [5, 5], 17), Err(Error::InvalidRadius)));
        let (mut tracker, _) = Tracker::start(plane(&data), [5, 5], 1).unwrap();
        assert_eq!(tracker.advance(Plane::new(32, 48, &data).unwrap()), Err(Error::ChangedExtent));
        for _ in 0..MAX_STEPS {
            assert!(matches!(tracker.advance(plane(&data)), Ok(Outcome::Tracked(_))));
        }
        tracker.reanchor(plane(&data), [5, 5]).unwrap();
        assert_eq!(tracker.advance(plane(&data)), Err(Error::BudgetExceeded));
    }

    #[test]
    fn rejects_folded_corrected_quads_and_missing_points() {
        let points = [[10., 10.], [30., 10.], [30., 20.], [10., 20.]];
        let mut samples = points.map(|p| Outcome::Tracked(Sample { reference: p, measured: p, evidence: Evidence::Manual }));
        let mut offsets = [[0.; 2]; 4];
        assert_eq!(corners(samples, offsets), Some(points));
        offsets[1] = [-22., 12.];
        assert_eq!(corners(samples, offsets), None);
        samples[3] = Outcome::Lost { confidence: 0.0 };
        assert_eq!(corners(samples, [[0.; 2]; 4]), None);
    }

    #[test]
    fn refines_toward_a_fractional_shift() {
        let mut data = [0; 48 * 32];
        stamp(&mut data, 20, 16, 0);
        let (mut tracker, _) = Tracker::start(plane(&data), [20, 16], 4).unwrap();
        // Blend a copy shifted one pixel right into the original (one third pixel).
        for row in data.as_chunks_mut::<48>().0 {
            for x in (1..48).rev() {
                row[x] = ((2 * u16::from(row[x]) + u16::from(row[x - 1])) / 3) as u8;
            }
        }
        let Outcome::Tracked(sample) = tracker.advance(plane(&data)).unwrap() else { panic!() };
        assert!(sample.measured[0] > 20.0 && sample.measured[0] <= 20.5);
    }
}
