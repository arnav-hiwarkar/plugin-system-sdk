//! Streaming four-feature tracking and immutable, corrected perspective plans.
//! All coordinates are crop-local pixel centers, x right and y down.
use crate::tracking::{self, Evidence, Outcome, Plane, Tracker};

pub type Point = [f64; 2];
pub type Quad = [Point; 4];
pub type Centers = [[i32; 2]; 4];
type Matrix = [[f64; 3]; 3];
const LIMIT: f64 = 65536.;
const MAX_FRAMES: usize = tracking::MAX_STEPS + 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Tracking(tracking::Error),
    UnsafeGeometry,
    InvalidKeys,
    Cancelled,
    TooLong,
}

impl From<tracking::Error> for Error {
    fn from(error: tracking::Error) -> Self {
        Self::Tracking(error)
    }
}

fn bounded(p: Point) -> bool {
    p.into_iter().all(|x| x.abs() <= LIMIT)
}

fn multiply(a: Matrix, b: Matrix) -> Matrix {
    a.map(|row| std::array::from_fn(|j| (0..3).map(|k| row[k] * b[k][j]).sum()))
}

// Projective inverses need only the adjugate. Reject ill-conditioned normalized
// matrices before composing the pixel-coordinate translations.
fn inverse(m: Matrix) -> Option<Matrix> {
    let [[a, b, c], [d, e, f], [g, h, i]] = m;
    let adj = [
        [e * i - f * h, c * h - b * i, b * f - c * e],
        [f * g - d * i, a * i - c * g, c * d - a * f],
        [d * h - e * g, b * g - a * h, a * e - b * d],
    ];
    let det = a * adj[0][0] + b * adj[1][0] + c * adj[2][0];
    let norm = |x: Matrix| x.into_iter().flatten().map(f64::abs).fold(0., f64::max);
    (det.abs() > 1e-9 * norm(m) * norm(adj)).then_some(adj)
}

fn cross([x, y]: Point, [u, v]: Point) -> f64 {
    x * v - y * u
}
fn sub([x, y]: Point, [u, v]: Point) -> Point {
    [x - u, y - v]
}

// Center and scale each point set to unit RMS radius. Solve the two
// projective terms of a unit-square map by closing its fourth corner.
fn basis(q: Quad) -> Option<(Matrix, Matrix)> {
    if !q.into_iter().all(bounded) {
        return None;
    }
    let [x, y]: Point = std::array::from_fn(|i| q.iter().map(|p| p[i]).sum::<f64>() / 4.);
    let centered = q.map(|p| sub(p, [x, y]));
    let r = (centered.iter().map(|[u, v]| u * u + v * v).sum::<f64>() / 4.).sqrt();
    for i in 0..4 {
        if cross(sub(q[(i + 1) % 4], q[i]), sub(q[(i + 2) % 4], q[i])) < (r * r * 1e-5).max(1.) {
            return None;
        }
    }
    let [a, b, c, d] = centered.map(|p| p.map(|v| v / r));
    let u = sub(b, c);
    let v = sub(d, c);
    let residual = sub(sub(a, b), sub(d, c));
    let g = cross(residual, v) / cross(u, v);
    let h = cross(u, residual) / cross(u, v);
    let row = |i: usize| [b[i] * (1. + g) - a[i], d[i] * (1. + h) - a[i], a[i]];
    let m = [row(0), row(1), [g, h, 1.]];
    let expand = [[r, 0., x], [0., r, y], [0., 0., 1.]];
    let shrink = [[1. / r, 0., -x / r], [0., 1. / r, -y / r], [0., 0., 1.]];
    Some((multiply(expand, m), multiply(inverse(m)?, shrink)))
}

fn eval([a, b, c]: [f64; 3], [x, y]: Point) -> f64 {
    a * x + b * y + c
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Warp(Matrix);

impl Warp {
    fn checked(mut m: Matrix, from: Quad, to: Quad) -> Option<Self> {
        // Normalize w at the centroid. Affine w takes its extrema at vertices.
        let scale = from.iter().map(|&p| eval(m[2], p)).sum::<f64>() / 4.;
        for x in m.iter_mut().flatten() {
            *x /= scale;
        }
        let warp = Self(m);
        for (p, q) in from.into_iter().zip(to) {
            if sub(warp.map(p)?, q).into_iter().any(|v| v.abs() > 1e-6) {
                return None;
            }
        }
        Some(warp)
    }

    /// No clipping or texture access. Refuse poles, the opposite sheet and huge coordinates.
    pub fn map(self, p: Point) -> Option<Point> {
        let w = eval(self.0[2], p);
        if !bounded(p) || !w.is_finite() || w < 1e-5 {
            return None;
        }
        let q = [eval(self.0[0], p) / w, eval(self.0[1], p) / w];
        bounded(q).then_some(q)
    }

    /// Check the entire inclusive pixel rectangle before using the row-major
    /// matrix. This does not grant permission to read mapped pixels.
    pub fn matrix_for(self, [x, y]: Point, [u, v]: Point) -> Option<Matrix> {
        if x > u || y > v {
            return None;
        }
        for p in [[x, y], [u, y], [u, v], [x, v]] {
            self.map(p)?;
        }
        Some(self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform {
    /// Reference to current. Also the pull map for stabilized output.
    pub placement: Warp,
    /// Current to reference. Also the pull map for a pinned overlay.
    pub stabilization: Warp,
}

/// Corresponding convex corners in clockwise screen order.
pub fn fit(reference: Quad, current: Quad) -> Option<Transform> {
    let (a, ai) = basis(reference)?;
    let (b, bi) = basis(current)?;
    Some(Transform {
        placement: Warp::checked(multiply(b, ai), reference, current)?,
        stabilization: Warp::checked(multiply(a, bi), current, reference)?,
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Loss {
    Feature { corner: usize, confidence: f32 },
    Geometry,
    NeedsAnchor,
    Correction,
}

#[derive(Debug, Clone, Copy)]
struct Measurement {
    points: Quad,
    evidence: [Evidence; 4],
    raw: Transform,
}

pub struct Solve {
    reference: Quad,
    frames: Vec<Result<Measurement, Loss>>,
}

pub struct Session {
    trackers: [Tracker; 4],
    solve: Solve,
}

fn checkpoint(cancel: &mut impl FnMut() -> bool) -> Result<(), Error> {
    if cancel() {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}

impl Session {
    pub fn start(
        plane: Plane<'_>,
        centers: Centers,
        radius: i32,
        mut cancel: impl FnMut() -> bool,
    ) -> Result<Self, Error> {
        let mut start = |center| {
            checkpoint(&mut cancel)?;
            Ok::<_, Error>(Tracker::start(plane, center, radius)?.0)
        };
        let [a, b, c, d] = centers;
        let trackers = [start(a)?, start(b)?, start(c)?, start(d)?];
        let reference = centers.map(|p| p.map(f64::from));
        let raw = fit(reference, reference).ok_or(Error::UnsafeGeometry)?;
        let first = Measurement {
            points: reference,
            evidence: [Evidence::Manual; 4],
            raw,
        };
        Ok(Self {
            trackers,
            solve: Solve {
                reference,
                frames: vec![Ok(first)],
            },
        })
    }

    pub fn loss(&self) -> Option<Loss> {
        self.solve.frames.last()?.as_ref().err().copied()
    }

    /// Consume the session so a partially advanced quartet can never be reused
    /// after cancellation or input error. None records a gap only after loss.
    pub fn push(
        mut self,
        plane: Option<Plane<'_>>,
        anchor: Option<Centers>,
        mut cancel: impl FnMut() -> bool,
    ) -> Result<Self, Error> {
        checkpoint(&mut cancel)?;
        if self.solve.frames.len() >= MAX_FRAMES {
            return Err(Error::TooLong);
        }
        if self.loss().is_some() && anchor.is_none() {
            self.solve.frames.push(Err(Loss::NeedsAnchor));
            return Ok(self);
        }
        let plane = plane.ok_or(tracking::Error::InvalidPlane)?;
        let mut points = [[0.; 2]; 4];
        let mut evidence = [Evidence::Manual; 4];
        for (i, tracker) in self.trackers.iter_mut().enumerate() {
            checkpoint(&mut cancel)?;
            let sample = if let Some(centers) = anchor {
                tracker.reanchor(plane, centers[i])?
            } else {
                match tracker.advance(plane)? {
                    Outcome::Tracked(s) => s,
                    Outcome::Lost { confidence } => {
                        checkpoint(&mut cancel)?;
                        self.solve.frames.push(Err(Loss::Feature {
                            corner: i,
                            confidence,
                        }));
                        return Ok(self);
                    }
                }
            };
            points[i] = sample.measured.map(f64::from);
            evidence[i] = sample.evidence;
        }
        checkpoint(&mut cancel)?;
        let frame = fit(self.solve.reference, points)
            .map(|raw| Measurement {
                points,
                evidence,
                raw,
            })
            .ok_or(Loss::Geometry);
        self.solve.frames.push(frame);
        Ok(self)
    }

    pub fn finish(self) -> Solve {
        self.solve
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Key {
    pub frame: usize,
    pub corner: usize,
    pub offset: Point,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub measured: Quad,
    pub evidence: [Evidence; 4],
    pub corrected: Quad,
    pub transform: Transform,
}

pub struct Plan(Vec<Result<Frame, Loss>>);

impl Plan {
    /// None outside the solve. A gap never returns a neighboring transform.
    pub fn seek(&self, frame: usize) -> Option<Result<&Frame, Loss>> {
        Some(self.0.get(frame)?.as_ref().map_err(|loss| *loss))
    }
}

impl Solve {
    pub fn reference(&self) -> Quad {
        self.reference
    }

    /// Strict (frame, corner) order. Each pin holds its first and last key
    /// within a continuous measured span. Unkeyed pins use zero.
    pub fn plan(&self, keys: &[Key], mut cancel: impl FnMut() -> bool) -> Result<Plan, Error> {
        checkpoint(&mut cancel)?;
        if keys.len() > self.frames.len() * 4 {
            return Err(Error::InvalidKeys);
        }
        let mut previous = None;
        let mut offsets = vec![[[0.; 2]; 4]; self.frames.len()];
        for key in keys {
            checkpoint(&mut cancel)?;
            let id = (key.frame, key.corner);
            if previous.is_some_and(|last| last >= id)
                || key.corner >= 4
                || !bounded(key.offset)
                || !matches!(self.frames.get(key.frame), Some(Ok(_)))
            {
                return Err(Error::InvalidKeys);
            }
            previous = Some(id);
        }
        let mut start = 0;
        while start < self.frames.len() {
            if self.frames[start].is_err() {
                start += 1;
                continue;
            }
            let end = start
                + self.frames[start..]
                    .iter()
                    .take_while(|f| f.is_ok())
                    .count();
            let span = &keys[keys.partition_point(|k| k.frame < start)
                ..keys.partition_point(|k| k.frame < end)];
            for corner in 0..4 {
                let mut pins = span.iter().filter(|k| k.corner == corner);
                let Some(mut left) = pins.next() else {
                    continue;
                };
                let mut right = pins.next();
                for (i, row) in offsets[start..end].iter_mut().enumerate() {
                    let frame = start + i;
                    if let Some(next) = right
                        && frame == next.frame
                    {
                        left = next;
                        right = pins.next();
                    }
                    row[corner] = match right {
                        Some(next) if frame > left.frame => {
                            let t = (frame - left.frame) as f64 / (next.frame - left.frame) as f64;
                            std::array::from_fn(|j| left.offset[j] * (1. - t) + next.offset[j] * t)
                        }
                        _ => left.offset,
                    };
                }
            }
            start = end;
        }
        let mut frames = Vec::with_capacity(self.frames.len());
        for (&measurement, delta) in self.frames.iter().zip(offsets) {
            checkpoint(&mut cancel)?;
            frames.push(measurement.and_then(|m| {
                let mut corrected = m.points;
                for (i, [dx, dy]) in delta.into_iter().enumerate() {
                    if [dx, dy] != [0.; 2] {
                        let [x, y] = self.reference[i];
                        corrected[i] = m
                            .raw
                            .placement
                            .map([x + dx, y + dy])
                            .ok_or(Loss::Correction)?;
                    }
                }
                let transform = fit(self.reference, corrected).ok_or(Loss::Correction)?;
                Ok(Frame {
                    measured: m.points,
                    evidence: m.evidence,
                    corrected,
                    transform,
                })
            }));
        }
        checkpoint(&mut cancel)?;
        Ok(Plan(frames))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PINS: Centers = [[12, 12], [52, 12], [52, 52], [12, 52]];
    const MOVED: Centers = [[15, 13], [49, 13], [52, 52], [12, 52]];
    fn quad(p: Centers) -> Quad {
        p.map(|v| v.map(f64::from))
    }
    fn crop(pins: Centers) -> Vec<u8> {
        let mut data = vec![0; 64 * 64];
        for [x, y] in pins {
            for j in 0..11 {
                for i in 0..11 {
                    data[(y as usize + j - 5) * 64 + x as usize + i - 5] =
                        ((i * 73 + j * 31 + i * j * 17) % 181) as u8;
                }
            }
        }
        data
    }
    fn plane(data: &[u8]) -> Plane<'_> {
        Plane::new(64, 64, data).unwrap()
    }
    fn session() -> Session {
        Session::start(plane(&crop(PINS)), PINS, 5, || false).unwrap()
    }
    fn close(p: Point, q: Point) {
        assert!(sub(p, q).iter().all(|x| x.abs() < 1e-7), "{p:?} vs {q:?}");
    }

    #[test]
    fn large_origin_and_perspective_round_trip() {
        let a = quad(PINS).map(|[x, y]| [x + 16000., y + 15000.]);
        let transform = fit(a, quad(MOVED)).unwrap();
        let p = [16032., 15032.];
        let q = transform.placement.map(p).unwrap();
        close(q, [32., 13. + 39. * 34. / 74.]);
        close(transform.stabilization.map(q).unwrap(), p);
    }

    #[test]
    fn refuses_bad_winding_flat_quads_and_extrapolated_poles() {
        let a = quad(PINS);
        let mut bad = a;
        bad.swap(1, 2);
        assert!(fit(a, bad).is_none());
        assert!(fit(a, a.map(|[x, y]| [x, y * 1e-8])).is_none());
        bad[0][0] = f64::NAN;
        assert!(fit(bad, a).is_none());
        let warp = fit(a, [[22., 12.], [42., 12.], [52., 52.], [12., 52.]])
            .unwrap()
            .placement;
        assert!(warp.matrix_for([0., 0.], [63., 63.]).is_some());
        assert!(warp.matrix_for([0., 0.], [63., 100.]).is_none());
        assert!(warp.map([32., 92.]).is_none());
        assert!(warp.map([f64::INFINITY, 0.]).is_none());
    }

    #[test]
    fn tracks_distinct_motion_and_projects_sparse_offsets_before_refitting() {
        let data = crop(MOVED);
        let solve = session()
            .push(Some(plane(&data)), None, || false)
            .unwrap()
            .push(Some(plane(&data)), None, || false)
            .unwrap()
            .finish();
        let key = |frame, x| Key {
            frame,
            corner: 0,
            offset: [x, 0.],
        };
        let plan = solve.plan(&[key(0, 0.), key(2, 10.)], || false).unwrap();
        let mid = plan.seek(1).unwrap().unwrap();
        assert_eq!(mid.measured, quad(MOVED));
        close(mid.corrected[0], [15. + 5. * 34. / 40., 13.]);
        close(
            mid.transform.stabilization.map(mid.corrected[0]).unwrap(),
            [12., 12.],
        );
        assert_eq!(plan.seek(3), None);
        assert!(plan.seek(0).unwrap().is_ok());
        assert_eq!(plan.seek(1), Some(Ok(mid)));
        assert_eq!(
            solve
                .plan(&[], || false)
                .unwrap()
                .seek(1)
                .unwrap()
                .unwrap()
                .corrected,
            quad(MOVED)
        );
        assert_eq!(
            solve.plan(&[key(0, 40.)], || false).unwrap().seek(0),
            Some(Err(Loss::Correction))
        );
        for keys in [
            [key(0, 1.), key(0, 2.)],
            [key(1, 1.), key(0, 2.)],
            [key(0, f64::NAN), key(1, 0.)],
        ] {
            assert!(matches!(
                solve.plan(&keys, || false),
                Err(Error::InvalidKeys)
            ));
        }
    }

    #[test]
    fn occlusion_breaks_interpolation_until_reviewed_anchor() {
        let lost = session()
            .push(Some(plane(&[0; 4096])), None, || false)
            .unwrap();
        assert!(matches!(lost.loss(), Some(Loss::Feature { corner: 0, .. })));
        let solve = lost
            .push(None, None, || false)
            .unwrap()
            .push(Some(plane(&crop(MOVED))), Some(MOVED), || false)
            .unwrap()
            .finish();
        let key = Key {
            frame: 0,
            corner: 1,
            offset: [2., 1.],
        };
        assert!(matches!(
            solve.plan(&[Key { frame: 1, ..key }], || false),
            Err(Error::InvalidKeys)
        ));
        let plan = solve.plan(&[key], || false).unwrap();
        assert_eq!(plan.seek(2), Some(Err(Loss::NeedsAnchor)));
        let recovered = plan.seek(3).unwrap().unwrap();
        assert_eq!(recovered.corrected, quad(MOVED));
        close(
            recovered.transform.stabilization.map([15., 13.]).unwrap(),
            [12., 12.],
        );
    }

    #[test]
    fn cancellation_and_manual_anchors_obey_bounds() {
        let data = crop(PINS);
        let mut polls = 0;
        assert!(matches!(
            session().push(Some(plane(&data)), None, || {
                polls += 1;
                polls == 3
            }),
            Err(Error::Cancelled)
        ));
        assert!(matches!(
            session().finish().plan(&[], || true),
            Err(Error::Cancelled)
        ));
        let mut s = session();
        for _ in 0..tracking::MAX_STEPS {
            s = s.push(Some(plane(&data)), Some(PINS), || false).unwrap();
        }
        assert!(matches!(
            s.push(Some(plane(&data)), Some(PINS), || false),
            Err(Error::TooLong)
        ));
    }
}
