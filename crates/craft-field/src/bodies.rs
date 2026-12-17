//! Fixed-rate rigid body baking for a frozen selection of planar layers.
use serde::{Deserialize, Serialize};

pub const HZ: u32 = 120;
pub const MAX_BODIES: usize = 16;
pub const MAX_VERTICES: usize = 16;
pub const MAX_STEPS: u32 = 1200;
pub const MAX_EVENTS: usize = 2048;
type V = [f64; 2];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub steps: u32,
    pub stride: u32,
    pub gravity: [f64; 2],
    pub floor: f64,
    pub bounce: f64,
    pub friction: f64,
    pub seed: u32,
    pub force: f64,
    pub joints: Vec<Joint>,
}

impl Default for Settings {
    fn default() -> Self {
        Self { steps: 240, stride: 4, gravity: [0., 980.], floor: 1080., bounce: 0.4, friction: 0.3, seed: 1, force: 0., joints: Vec::new() }
    }
}

/// Distance constraint between two local points relative to the native pivots.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Joint {
    pub a: usize,
    pub b: usize,
    pub anchor_a: [f64; 2],
    pub anchor_b: [f64; 2],
    pub length: f64,
}

/// Host-owned snapshot, in selection order. Vertices are scaled local offsets from position.
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    pub position: [f64; 2],
    pub degrees: f64,
    pub vertices: Vec<[f64; 2]>,
    pub mass: f64,
    pub pinned: bool,
    pub velocity: [f64; 2],
    pub spin: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub position: [f64; 2],
    pub degrees: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub tick: u32,
    pub poses: Vec<Pose>,
}

/// Contact begins at tick / HZ seconds. None denotes the floor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Event {
    pub tick: u32,
    pub a: usize,
    pub b: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bake {
    pub samples: Vec<Sample>,
    pub events: Vec<Event>,
}

fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1]]
}
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1]]
}
fn mul(a: V, k: f64) -> V {
    [a[0] * k, a[1] * k]
}
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn perp(a: V) -> V {
    [-a[1], a[0]]
}
fn cross(a: V, b: V) -> f64 {
    dot(perp(a), b)
}
fn length(a: V) -> f64 {
    dot(a, a).sqrt()
}
fn rotate(a: V, (s, c): (f64, f64)) -> V {
    add(mul(a, c), mul(perp(a), s))
}
fn bounded(a: V, limit: f64) -> bool {
    a.into_iter().all(|x| x.abs() <= limit)
}

struct State<'a> {
    input: &'a Body,
    offset: V,
    center: V,
    angle: f64,
    velocity: V,
    omega: f64,
    inv_mass: f64,
    inv_inertia: f64,
}

impl<'a> State<'a> {
    fn new(input: &'a Body) -> Result<Self, &'static str> {
        let points = &input.vertices;
        if !(3..=MAX_VERTICES).contains(&points.len())
            || !points.iter().all(|&p| bounded(p, 32768.))
            || !bounded(input.position, 1e6)
            || !(-1e6..=1e6).contains(&input.degrees)
            || !(0.001..=1e6).contains(&input.mass)
            || !bounded(input.velocity, 1e5)
            || !(-3600.0..=3600.0).contains(&input.spin)
            || (input.pinned && (input.velocity != [0.; 2] || input.spin != 0.))
        {
            return Err("Use finite layer geometry, mass and motion. Pins must start at rest.");
        }
        let n = points.len();
        let origin = points[0];
        let winding = cross(sub(points[1], origin), sub(points[2], origin)).signum();
        let mut twice_area = 0.;
        let mut first = [0.; 2];
        let mut second = 0.;
        for i in 0..n {
            let next = (i + 1) % n;
            let edge = sub(points[next], points[i]);
            // Every other vertex must lie strictly on the interior side, including for star inputs.
            if length(edge) < 0.01 || points.iter().enumerate().any(|(j, &p)| j != i && j != next && winding * cross(edge, sub(p, points[i])) <= 1e-6)
            {
                return Err("Use a strictly convex perimeter without repeated points.");
            }
            let a = sub(points[i], origin);
            let b = sub(points[next], origin);
            let area = cross(a, b);
            twice_area += area;
            first = add(first, mul(add(a, b), area));
            second += area * (dot(a, a) + dot(a, b) + dot(b, b));
        }
        let centroid = mul(first, 1. / (3. * twice_area));
        let offset = add(origin, centroid);
        let moment = second / (6. * twice_area) - dot(centroid, centroid);
        if twice_area.abs() < 0.02 || moment < 1e-5 {
            return Err("Layer area is too small.");
        }
        let inv_mass = if input.pinned { 0. } else { 1. / input.mass };
        let angle = input.degrees.to_radians();
        Ok(Self {
            input,
            offset,
            center: add(input.position, rotate(offset, angle.sin_cos())),
            angle,
            velocity: input.velocity,
            omega: input.spin.to_radians(),
            inv_mass,
            inv_inertia: inv_mass / moment,
        })
    }

    fn arm(&self, p: V) -> V {
        rotate(sub(p, self.offset), self.angle.sin_cos())
    }
    fn pose(&self) -> Pose {
        if self.input.pinned {
            return Pose { position: self.input.position, degrees: self.input.degrees };
        }
        Pose { position: add(self.center, self.arm([0.; 2])), degrees: self.angle.to_degrees() }
    }
    fn polygon(&self) -> Polygon {
        let mut poly = Polygon { data: [[0.; 2]; MAX_VERTICES], len: self.input.vertices.len() };
        let rotation = self.angle.sin_cos();
        for (out, &p) in poly.data.iter_mut().zip(&self.input.vertices) {
            *out = add(self.center, rotate(sub(p, self.offset), rotation));
        }
        poly
    }
    fn speed(&self, r: V) -> V {
        add(self.velocity, mul(perp(r), self.omega))
    }
    fn mobility(&self, r: V, n: V) -> f64 {
        self.inv_mass + self.inv_inertia * cross(r, n).powi(2)
    }
    fn impulse(&mut self, r: V, j: V) {
        self.velocity = add(self.velocity, mul(j, self.inv_mass));
        self.omega += cross(r, j) * self.inv_inertia;
    }
    fn project(&mut self, r: V, j: V) {
        self.center = add(self.center, mul(j, self.inv_mass));
        self.angle += cross(r, j) * self.inv_inertia;
    }
}

struct Polygon {
    data: [V; MAX_VERTICES],
    len: usize,
}
impl Polygon {
    fn points(&self) -> &[V] {
        &self.data[..self.len]
    }
    fn span(&self, n: V) -> (f64, f64) {
        self.points().iter().map(|&p| dot(p, n)).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| (lo.min(x), hi.max(x)))
    }
    fn support(&self, n: V, plane: f64) -> (f64, f64) {
        self.points()
            .iter()
            .filter(|&&p| (dot(p, n) - plane).abs() < 1e-6)
            .map(|&p| dot(p, perp(n)))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| (lo.min(x), hi.max(x)))
    }
}

struct Contact {
    normal: V,
    point: V,
    depth: f64,
}

fn contact(a: &Polygon, b: &Polygon) -> Option<Contact> {
    let mut depth = f64::INFINITY;
    let mut normal = [0.; 2];
    for poly in [a, b] {
        for (i, &p) in poly.points().iter().enumerate() {
            let edge = sub(poly.data[(i + 1) % poly.len], p);
            let axis = mul(perp(edge), 1. / length(edge));
            let (al, ah) = a.span(axis);
            let (bl, bh) = b.span(axis);
            // Test both escapes. Interval intersection alone underestimates containment.
            if ah < bl || bh < al {
                return None;
            }
            if ah - bl < depth {
                depth = ah - bl;
                normal = axis;
            }
            if bh - al < depth {
                depth = bh - al;
                normal = mul(axis, -1.);
            }
        }
    }
    let ah = a.span(normal).1;
    let bl = b.span(normal).0;
    let (l1, h1) = a.support(normal, ah);
    let (l2, h2) = b.support(normal, bl);
    let tangent = 0.5 * (l1.max(l2) + h1.min(h2));
    Some(Contact { normal, depth, point: add(mul(normal, 0.5 * (ah + bl)), mul(perp(normal), tangent)) })
}

fn floor_contact(a: &Polygon, floor: f64) -> Option<Contact> {
    let normal = [0., 1.];
    let bottom = a.span(normal).1;
    if bottom < floor {
        return None;
    }
    let (l, h) = a.support(normal, bottom);
    Some(Contact { normal, depth: bottom - floor, point: [-0.5 * (l + h), bottom] })
}

fn resolve(a: &mut State<'_>, mut b: Option<&mut State<'_>>, hit: Contact, settings: &Settings) {
    let n = hit.normal;
    let ra = sub(hit.point, a.center);
    let rb = b.as_ref().map_or([0.; 2], |x| sub(hit.point, x.center));
    let closing = dot(sub(a.speed(ra), b.as_ref().map_or([0.; 2], |x| x.speed(rb))), n);
    if closing > 0. {
        let bounce = if closing < 10. { 0. } else { settings.bounce };
        let magnitude = (1. + bounce) * closing / (a.mobility(ra, n) + b.as_ref().map_or(0., |x| x.mobility(rb, n)));
        let j = mul(n, magnitude);
        a.impulse(ra, mul(j, -1.));
        if let Some(x) = b.as_deref_mut() {
            x.impulse(rb, j);
        }
        let t = perp(n);
        let slide = dot(sub(a.speed(ra), b.as_ref().map_or([0.; 2], |x| x.speed(rb))), t);
        let limit = settings.friction * magnitude;
        let friction = mul(t, (slide / (a.mobility(ra, t) + b.as_ref().map_or(0., |x| x.mobility(rb, t)))).clamp(-limit, limit));
        a.impulse(ra, mul(friction, -1.));
        if let Some(x) = b.as_deref_mut() {
            x.impulse(rb, friction);
        }
    }
    let shift = mul(n, hit.depth / (a.inv_mass + b.as_ref().map_or(0., |x| x.inv_mass)));
    a.center = sub(a.center, mul(shift, a.inv_mass));
    if let Some(x) = b {
        x.center = add(x.center, mul(shift, x.inv_mass));
    }
}

fn constrain(a: &mut State<'_>, b: &mut State<'_>, joint: &Joint) {
    let ra = a.arm(joint.anchor_a);
    let rb = b.arm(joint.anchor_b);
    let delta = sub(add(b.center, rb), add(a.center, ra));
    let size = length(delta);
    let n = if size > 1e-9 { mul(delta, 1. / size) } else { [1., 0.] };
    let inv = a.mobility(ra, n) + b.mobility(rb, n);
    let j = mul(n, dot(sub(b.speed(rb), a.speed(ra)), n) / inv);
    a.impulse(ra, j);
    b.impulse(rb, mul(j, -1.));
    let shift = mul(n, (size - joint.length) / inv);
    a.project(ra, shift);
    b.project(rb, mul(shift, -1.));
}

fn pair<'s, 'a>(states: &'s mut [State<'a>], i: usize, j: usize) -> (&'s mut State<'a>, &'s mut State<'a>) {
    if i > j {
        let (left, right) = states.split_at_mut(i);
        (&mut right[0], &mut left[j])
    } else {
        let (left, right) = states.split_at_mut(j);
        (&mut left[i], &mut right[0])
    }
}

// Stable per-slot force samples, independent of solver iterations and sample stride.
fn wind(seed: u32, index: usize, tick: u32) -> f64 {
    let mut x = seed ^ (index as u32).wrapping_mul(0x9e3779b9) ^ tick.wrapping_mul(0x85ebca6b);
    x = (x ^ (x >> 16)).wrapping_mul(0x7feb352d);
    x = (x ^ (x >> 15)).wrapping_mul(0x846ca68b);
    f64::from(x ^ (x >> 16)) / f64::from(u32::MAX) * 2. - 1.
}

impl Settings {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !(1..=MAX_STEPS).contains(&self.steps)
            || !(1..=self.steps).contains(&self.stride)
            || !bounded(self.gravity, 1e5)
            || !(-1e6..=1e6).contains(&self.floor)
            || !(0.0..=1.).contains(&self.bounce)
            || !(0.0..=1.).contains(&self.friction)
            || !(0.0..=1e5).contains(&self.force)
            || self.joints.len() > MAX_BODIES
        {
            return Err("Check bake duration, sampling, forces, floor, materials and joint count.");
        }
        for j in &self.joints {
            if j.a == j.b
                || j.a.max(j.b) >= MAX_BODIES
                || !bounded(j.anchor_a, 32768.)
                || !bounded(j.anchor_b, 32768.)
                || !(0.01..=1e6).contains(&j.length)
            {
                return Err("Use distinct body slots and finite anchors and joint length.");
            }
        }
        Ok(())
    }

    pub fn bake(&self, bodies: &[Body], cancelled: &dyn Fn() -> bool) -> Result<Bake, &'static str> {
        self.validate()?;
        let count = bodies.len();
        if !(1..=MAX_BODIES).contains(&count) || bodies.iter().all(|b| b.pinned) {
            return Err("Select one to sixteen bodies including a movable body.");
        }
        for j in &self.joints {
            if j.a.max(j.b) >= count || (bodies[j.a].pinned && bodies[j.b].pinned) {
                return Err("Each joint needs two selected layers and at least one movable end.");
            }
        }
        let mut states = bodies.iter().map(State::new).collect::<Result<Vec<_>, _>>()?;
        let initial = bodies.iter().map(|b| Pose { position: b.position, degrees: b.degrees }).collect();
        let mut bake = Bake { samples: vec![Sample { tick: 0, poses: initial }], events: Vec::new() };
        let mut previous = [[false; MAX_BODIES + 1]; MAX_BODIES];
        let dt = 1. / f64::from(HZ);
        for tick in 1..=self.steps {
            let mut touching = [[false; MAX_BODIES + 1]; MAX_BODIES];
            for (i, s) in states.iter_mut().enumerate() {
                if s.input.pinned {
                    continue;
                }
                let acceleration = add(self.gravity, [wind(self.seed, i, tick) * self.force * s.inv_mass, 0.]);
                s.velocity = add(s.velocity, mul(acceleration, dt));
                s.center = add(s.center, mul(s.velocity, dt));
                s.angle += s.omega * dt;
            }
            for _ in 0..6 {
                if cancelled() {
                    return Err("Bake cancelled.");
                }
                for j in &self.joints {
                    let (a, b) = pair(&mut states, j.a, j.b);
                    constrain(a, b, j);
                }
                for i in 0..count {
                    for k in i + 1..count {
                        let (a, b) = pair(&mut states, i, k);
                        if a.input.pinned && b.input.pinned {
                            continue;
                        }
                        if let Some(hit) = contact(&a.polygon(), &b.polygon()) {
                            touching[i][k + 1] = true;
                            resolve(a, Some(b), hit, self);
                        }
                    }
                    let a = &mut states[i];
                    if !a.input.pinned
                        && let Some(hit) = floor_contact(&a.polygon(), self.floor)
                    {
                        touching[i][0] = true;
                        resolve(a, None, hit, self);
                    }
                }
                if states.iter().any(|s| {
                    !bounded(s.center, 1e7) || !bounded(s.velocity, 1e7) || !(-1e4..=1e4).contains(&s.omega) || !(-1e6..=1e6).contains(&s.angle)
                }) {
                    return Err("Motion exceeded the bake range. Reduce forces or joint strain.");
                }
            }
            for (a, row) in touching.iter().enumerate().take(count) {
                for (slot, &active) in row.iter().enumerate() {
                    if active && !previous[a][slot] {
                        if bake.events.len() >= MAX_EVENTS {
                            return Err("Too many impacts. Shorten the bake.");
                        }
                        bake.events.push(Event { tick, a, b: slot.checked_sub(1) });
                    }
                }
            }
            previous = touching;
            if tick % self.stride == 0 || tick == self.steps {
                bake.samples.push(Sample { tick, poses: states.iter().map(State::pose).collect() });
            }
        }
        if cancelled() {
            return Err("Bake cancelled.");
        }
        Ok(bake)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: f64, y: f64) -> Body {
        Body {
            position: [x, y],
            degrees: 0.,
            vertices: vec![[-5., -5.], [5., -5.], [5., 5.], [-5., 5.]],
            mass: 1.,
            pinned: false,
            velocity: [0.; 2],
            spin: 0.,
        }
    }

    #[test]
    fn edge_impact_transfers_momentum_and_rotates() {
        let mut a = square(0., 0.);
        a.velocity = [120., 0.];
        let b = square(10.5, 6.);
        let cfg = Settings { gravity: [0.; 2], steps: 2, stride: 1, friction: 0., ..Default::default() };
        let result = cfg.bake(&[a, b], &|| false).unwrap();
        assert_eq!(result.events, vec![Event { tick: 1, a: 0, b: Some(1) }]);
        let poses = &result.samples[2].poses;
        assert!(poses[1].position[0] > 10.5);
        assert!((poses[0].position[0] + poses[1].position[0] - 12.5).abs() < 1e-8);
        assert!(poses[0].degrees > 0. && poses[1].degrees > 0.);
    }

    #[test]
    fn rotated_separating_axis_and_containment() {
        let mut a = square(0., 0.);
        a.degrees = 45.;
        let mut b = square(9., 9.);
        b.vertices.reverse();
        let poly = State::new(&a).unwrap().polygon();
        assert!(contact(&poly, &State::new(&b).unwrap().polygon()).is_none());
        b.position = [0.; 2];
        for point in &mut b.vertices {
            *point = mul(*point, 0.1);
        }
        let depth = contact(&poly, &State::new(&b).unwrap().polygon()).unwrap().depth;
        let expected = 5. + 0.5 * std::f64::consts::SQRT_2;
        assert!((depth - expected).abs() < 1e-12);
    }

    #[test]
    fn friction_and_floor_begin_events() {
        let mut a = square(0., 5.);
        a.velocity = [100., 50.];
        let cfg = Settings { steps: 2, stride: 1, bounce: 0., floor: 10., ..Default::default() };
        let result = cfg.bake(&[a], &|| false).unwrap();
        assert_eq!(result.events, vec![Event { tick: 1, a: 0, b: None }]);
        let pose = result.samples[2].poses[0];
        assert!(pose.degrees > 0. && pose.position[0] < 200. / 120.);
        assert!(pose.position[1] <= 5.);
    }

    #[test]
    fn pivot_orbits_centroid_without_wrapping() {
        let mut a = square(0., 0.);
        for point in &mut a.vertices {
            point[0] += 10.;
        }
        a.spin = 450.;
        let cfg = Settings { steps: 120, gravity: [0.; 2], ..Default::default() };
        let result = cfg.bake(&[a], &|| false).unwrap();
        let pose = result.samples.last().unwrap().poses[0];
        assert!(length(sub(pose.position, [10., -10.])) < 1e-8);
        assert!((pose.degrees - 450.).abs() < 1e-8);
    }

    #[test]
    fn reversed_joint_keeps_pin_and_rest_length() {
        let mut pin = square(0., 0.);
        pin.pinned = true;
        let ball = square(110., 0.);
        let joint = Joint { a: 1, b: 0, anchor_a: [0.; 2], anchor_b: [10., 0.], length: 100. };
        let cfg = Settings { joints: vec![joint], ..Default::default() };
        let result = cfg.bake(&[pin, ball], &|| false).unwrap();
        for sample in &result.samples {
            assert_eq!(sample.poses[0], result.samples[0].poses[0]);
            assert!((length(sub(sample.poses[1].position, [10., 0.])) - 100.).abs() < 1e-7);
        }
        assert!(result.samples[1].poses[1].position[1] > 0.);
    }

    #[test]
    fn markers_are_ordered_and_independent_of_sampling() {
        let bodies = [square(0., 5.), square(50., 5.)];
        let mut cfg = Settings { steps: 25, stride: 1, force: 50., floor: 10., bounce: 0., friction: 0., ..Default::default() };
        let dense = cfg.bake(&bodies, &|| false).unwrap();
        assert_eq!(dense.events.len(), 2);
        assert!(dense.events[0] < dense.events[1]);
        cfg.stride = 7;
        let sparse = cfg.bake(&bodies, &|| false).unwrap();
        assert_eq!(sparse.events, dense.events);
        assert_eq!(sparse.samples.last(), dense.samples.last());
        assert_eq!(sparse, cfg.bake(&bodies, &|| false).unwrap());
        cfg.seed += 1;
        assert_ne!(sparse.samples, cfg.bake(&bodies, &|| false).unwrap().samples);
    }

    #[test]
    fn reject_invalid_selection_and_interrupted_bakes() {
        let mut a = square(0., 0.);
        let cfg = Settings::default();
        let calls = std::cell::Cell::new(0);
        assert!(
            cfg.bake(std::slice::from_ref(&a), &|| {
                calls.set(calls.get() + 1);
                calls.get() > 10
            })
            .is_err()
        );
        assert!(calls.get() > 10);
        assert!(Settings { stride: 0, ..Default::default() }.validate().is_err());
        assert!(Settings { steps: MAX_STEPS + 1, ..Default::default() }.validate().is_err());
        assert!(Settings { force: f64::NAN, ..Default::default() }.validate().is_err());
        assert!(cfg.bake(&vec![a.clone(); MAX_BODIES + 1], &|| false).is_err());
        a.vertices.swap(0, 1);
        assert!(cfg.bake(&[a], &|| false).is_err());
    }
}
