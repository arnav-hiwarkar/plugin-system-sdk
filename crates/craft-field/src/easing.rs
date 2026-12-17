//! Normalized temporal easing. Only the host resolves key identities and adjacent segments.
use crate::timing::Timing;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Side {
    #[default]
    Outgoing,
    Incoming,
}

impl Side {
    pub fn other(self) -> Self {
        match self {
            Self::Outgoing => Self::Incoming,
            Self::Incoming => Self::Outgoing,
        }
    }
}

/// Coordinates from the start of the segment, including for the incoming handle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub time: f64,
    pub progress: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Velocity {
    pub influence: f64,
    /// Multiples of mean velocity in the editor, value units per second in a proposal.
    pub speed: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Curve {
    outgoing: Point,
    incoming: Point,
}

impl Default for Curve {
    fn default() -> Self {
        Self { outgoing: Point { time: 1.0 / 3.0, progress: 0.0 }, incoming: Point { time: 2.0 / 3.0, progress: 1.0 } }
    }
}

impl Curve {
    pub fn new(outgoing: Point, incoming: Point) -> Result<Self, &'static str> {
        if !(0.001..=0.999).contains(&outgoing.time) || !(0.001..=0.999).contains(&incoming.time) || outgoing.time > incoming.time {
            return Err("Keep time handles in order and between 0.1% and 99.9%.");
        }
        if ![outgoing, incoming].iter().all(|p| (-0.5..=1.5).contains(&p.progress)) {
            return Err("Reduce velocity or influence to keep progress between −50% and 150%.");
        }
        Ok(Self { outgoing, incoming })
    }

    pub fn point(self, side: Side) -> Point {
        match side {
            Side::Outgoing => self.outgoing,
            Side::Incoming => self.incoming,
        }
    }

    pub fn velocity(self, side: Side) -> Velocity {
        let p = self.point(side);
        let (influence, rise) = match side {
            Side::Outgoing => (p.time, p.progress),
            Side::Incoming => (1.0 - p.time, 1.0 - p.progress),
        };
        Velocity { influence, speed: rise / influence }
    }

    /// Grid snapping is for direct manipulation. Numeric edits can bypass it.
    pub fn with_point(self, side: Side, mut point: Point, snap: bool) -> Result<Self, &'static str> {
        if snap && (0.0..=1.0).contains(&point.time) && (-0.5..=1.5).contains(&point.progress) {
            let grid = |x: f64| (x * 20.0).round() / 20.0;
            point.time = grid(point.time).clamp(0.001, 0.999);
            point.progress = grid(point.progress);
        }
        match side {
            Side::Outgoing => Self::new(point, self.incoming),
            Side::Incoming => Self::new(self.outgoing, point),
        }
    }

    pub fn with_velocity(self, side: Side, velocity: Velocity) -> Result<Self, &'static str> {
        let Velocity { influence, speed } = velocity;
        let rise = influence * speed;
        let point = match side {
            Side::Outgoing => Point { time: influence, progress: rise },
            Side::Incoming => Point { time: 1.0 - influence, progress: 1.0 - rise },
        };
        self.with_point(side, point, false)
    }

    /// Progress at elapsed time, inverting the time cubic before evaluating progress.
    pub fn sample(self, time: f64) -> Result<f64, &'static str> {
        if !(0.0..=1.0).contains(&time) {
            return Err("Sample within the segment from 0 to 1.");
        }
        if time == 0.0 || time == 1.0 {
            return Ok(time);
        }
        let cubic = |t: f64, a: f64, b: f64| {
            let s = 1.0 - t;
            t * (3.0 * s * (s * a + t * b) + t * t)
        };
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..48 {
            let mid = (lo + hi) * 0.5;
            if cubic(mid, self.outgoing.time, self.incoming.time) < time { lo = mid } else { hi = mid }
        }
        Ok(cubic((lo + hi) * 0.5, self.outgoing.progress, self.incoming.progress))
    }

    /// All selected keys or one error. Identity and order are preserved.
    pub fn propose<K: Copy + Eq>(self, selected: &[SelectedKey<K>]) -> Result<Vec<KeyEdit<K>>, &'static str> {
        if !(1..=Timing::KEYS).contains(&selected.len()) {
            return Err("Select 1 to 128 keys. Split larger selections.");
        }
        let mut edits = Vec::with_capacity(selected.len());
        for key in selected {
            if key.locked {
                return Err("Unlock the layer or remove its keys from the selection.");
            }
            if edits.iter().any(|edit: &KeyEdit<K>| edit.id == key.id) {
                return Err("Select each key once. Refresh the selection.");
            }
            if key.incoming.is_none() && key.outgoing.is_none() {
                return Err("Select keys with at least one adjacent active key.");
            }
            if let (Some(a), Some(b)) = (key.incoming, key.outgoing)
                && std::mem::discriminant(&a.change) != std::mem::discriminant(&b.change)
            {
                return Err("Adjacent segments must use the same value type. Refresh the selection.");
            }
            edits.push(KeyEdit {
                id: key.id,
                incoming: key.incoming.map(|s| self.convert(Side::Incoming, s)).transpose()?,
                outgoing: key.outgoing.map(|s| self.convert(Side::Outgoing, s)).transpose()?,
            });
        }
        Ok(edits)
    }

    fn convert(self, side: Side, segment: Segment) -> Result<Vec<Velocity>, &'static str> {
        let seconds = segment.seconds;
        if !seconds.is_finite() || seconds <= 0.0 {
            return Err("Refresh the selection. Adjacent keys need distinct, increasing times.");
        }
        let v = self.velocity(side);
        let native = |delta: f64| {
            let speed = delta / seconds * v.speed;
            if !speed.is_finite() || speed.abs() > 1.0e9 {
                return Err("Use finite values and reduce velocity or increase the key spacing.");
            }
            Ok(Velocity { speed, ..v })
        };
        match segment.change {
            Change::Scalar(delta) => Ok(vec![native(delta)?]),
            Change::Components(delta) => delta.into_iter().map(native).collect(),
            Change::Path(length) => {
                if !length.is_finite() || length <= 1e-12 {
                    return Err("Select a Position segment with a measurable motion path.");
                }
                if self.outgoing.progress < 0.0 || self.incoming.progress > 1.0 || self.outgoing.progress > self.incoming.progress {
                    return Err("Keep progress handles ordered within 0–100% for motion paths, or select non-spatial keys separately.");
                }
                Ok(vec![native(length)?])
            }
        }
    }
}

/// Signed end minus start on each axis, or the actual spatial arc length.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Change {
    Scalar(f64),
    Components([f64; 3]),
    Path(f64),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Segment {
    pub seconds: f64,
    pub change: Change,
}

/// Use None only when the corresponding neighbour does not exist.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SelectedKey<K> {
    pub id: K,
    pub locked: bool,
    pub incoming: Option<Segment>,
    pub outgoing: Option<Segment>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct KeyEdit<K> {
    pub id: K,
    pub incoming: Option<Vec<Velocity>>,
    pub outgoing: Option<Vec<Velocity>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(id: usize, change: Change) -> SelectedKey<usize> {
        SelectedKey { id, locked: false, incoming: None, outgoing: Some(Segment { seconds: 2.0, change }) }
    }

    #[test]
    fn preview_inverts_time_and_preserves_signed_velocity() {
        let curve = Curve::default()
            .with_velocity(Side::Outgoing, Velocity { influence: 0.2, speed: -1.0 })
            .unwrap()
            .with_velocity(Side::Incoming, Velocity { influence: 0.4, speed: 0.5 })
            .unwrap();
        let midpoint = curve.sample(0.425).unwrap();
        assert!((midpoint - 0.35).abs() < 1e-12);
        assert!(curve.sample(0.01).unwrap() < 0.0);
        assert!((curve.velocity(Side::Incoming).speed - 0.5).abs() < 1e-12);
        assert!(curve.sample(f64::NAN).is_err());
    }

    #[test]
    fn ordered_time_and_grid_preserve_a_linear_curve() {
        let curve = Curve::default()
            .with_point(Side::Outgoing, Point { time: 0.23, progress: 0.24 }, true)
            .unwrap()
            .with_point(Side::Incoming, Point { time: 0.56, progress: 0.56 }, false)
            .unwrap();
        assert_eq!(curve.point(Side::Outgoing).time, 0.25);
        for i in 0..=100 {
            let t = f64::from(i) / 100.0;
            assert!((curve.sample(t).unwrap() - t).abs() < 1e-12);
        }
        for time in [0.0, 0.57, f64::NAN, f64::INFINITY] {
            assert!(curve.with_point(Side::Outgoing, Point { time, progress: 0.0 }, false).is_err());
        }
        for speed in [f64::NAN, f64::INFINITY, 100.0] {
            assert!(curve.with_velocity(Side::Incoming, Velocity { influence: 0.2, speed }).is_err());
        }
    }

    #[test]
    fn each_side_uses_its_own_duration_delta_and_dimension_count() {
        let mut scalar = key(7, Change::Scalar(-20.0));
        scalar.incoming = Some(Segment { seconds: 4.0, change: Change::Scalar(8.0) });
        let mut path = key(4, Change::Path(24.0));
        path.incoming = path.outgoing.take();
        let curve = Curve::new(Point { time: 0.25, progress: 0.5 }, Point { time: 0.75, progress: 0.875 }).unwrap();
        let edits = curve.propose(&[scalar, path, key(1, Change::Components([2.0, -8.0, 0.0]))]).unwrap();
        assert_eq!(edits.iter().map(|e| e.id).collect::<Vec<_>>(), [7, 4, 1]);
        assert_eq!(edits[0].incoming.as_ref().unwrap()[0].speed, 1.0);
        assert_eq!(edits[0].outgoing.as_ref().unwrap()[0].speed, -20.0);
        assert_eq!(edits[1].incoming.as_deref().unwrap(), &[Velocity { speed: 6.0, influence: 0.25 }]);
        assert!(edits[1].outgoing.is_none() && edits[2].incoming.is_none());
        let speeds: Vec<_> = edits[2].outgoing.as_ref().unwrap().iter().map(|v| v.speed).collect();
        assert_eq!(speeds, [2.0, -8.0, 0.0]);
    }

    #[test]
    fn no_partial_proposal_for_bad_or_oversized_selections() {
        let valid = key(1, Change::Scalar(1.0));
        let next = key(2, Change::Scalar(1.0));
        let curve = Curve::default();
        for invalid in [
            valid,
            SelectedKey { locked: true, ..next },
            SelectedKey { outgoing: None, ..next },
            SelectedKey { incoming: Some(Segment { seconds: 0.0, change: Change::Scalar(1.0) }), ..next },
            SelectedKey { incoming: key(3, Change::Path(1.0)).outgoing, ..next },
            key(2, Change::Scalar(f64::NAN)),
            key(2, Change::Path(0.0)),
        ] {
            assert!(curve.propose(&[valid, invalid]).is_err());
        }
        let keys: Vec<_> = (0..=Timing::KEYS).map(|id| SelectedKey { id, ..valid }).collect();
        assert!(curve.propose(&keys[..Timing::KEYS]).is_ok());
        assert!(curve.propose(&keys).is_err());
        let overshoot = curve.with_point(Side::Incoming, Point { time: 0.8, progress: 1.1 }, false).unwrap();
        assert!(overshoot.propose(&[valid]).is_ok());
        assert!(overshoot.propose(&[valid, key(2, Change::Path(2.0))]).is_err());
    }
}
