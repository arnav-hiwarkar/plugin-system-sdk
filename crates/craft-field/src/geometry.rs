use super::{Vector, dot, smooth};

fn sub(a: Vector, b: Vector) -> Vector {
    std::array::from_fn(|i| a[i] - b[i])
}

fn length(v: Vector) -> f32 {
    dot(v, v).sqrt()
}

pub(super) fn distance(a: Vector, b: Vector) -> f32 {
    length(sub(a, b))
}

pub(super) fn box_distance(point: Vector, extent: Vector) -> f32 {
    let d = sub(point.map(f32::abs), extent.map(f32::abs));
    length(d.map(|v| v.max(0.0))) + d[0].max(d[1]).max(d[2]).min(0.0)
}

pub(super) fn segment(point: Vector, a: Vector, b: Vector) -> f32 {
    let offset = sub(point, a);
    let axis = sub(b, a);
    let squared = dot(axis, axis);
    if squared <= 1e-16 {
        return length(offset);
    }
    let t = (dot(offset, axis) / squared).clamp(0.0, 1.0);
    length(sub(offset, axis.map(|x| t * x)))
}

pub(super) fn diffuse(normal: Vector, light: Vector) -> f32 {
    let incident = dot(normal, light);
    if incident <= 0.0 {
        return 0.0;
    }
    let n = dot(normal, normal);
    let l = dot(light, light);
    if n <= 1e-16 || l <= 1e-16 { 0.0 } else { (incident / (n * l).sqrt()).min(1.0) }
}

pub(super) fn reflect(incident: Vector, normal: Vector) -> Vector {
    let squared = dot(normal, normal);
    if squared <= 1e-16 {
        return incident;
    }
    let scale = 2.0 * dot(incident, normal) / squared;
    sub(incident, normal.map(|x| x * scale))
}

pub(super) struct Rotation {
    axis: Vector,
    sin: f32,
    cos: f32,
}

impl Rotation {
    pub(super) fn new(axis: Vector, angle: f32) -> Self {
        let len = length(axis);
        if len <= 1e-8 {
            return Self { axis: [0.0; 3], sin: 0.0, cos: 1.0 };
        }
        let (sin, cos) = angle.sin_cos();
        Self { axis: axis.map(|v| v / len), sin, cos }
    }

    pub(super) fn apply(&self, point: Vector) -> Vector {
        let [x, y, z] = self.axis;
        let [u, v, w] = point;
        let cross = [y * w - z * v, z * u - x * w, x * v - y * u];
        let parallel = (1.0 - self.cos) * dot(self.axis, point);
        std::array::from_fn(|i| self.cos * point[i] + self.sin * cross[i] + parallel * self.axis[i])
    }
}

pub(super) fn hash_cell(cell: [i32; 3]) -> f32 {
    let mut h = 0x811c_9dc5_u32;
    for x in cell {
        h = (h ^ x as u32).wrapping_mul(0x0100_0193);
    }
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb_352d);
    h = (h ^ (h >> 15)).wrapping_mul(0x846c_a68b);
    ((h ^ (h >> 16)) >> 8) as f32 / 16_777_216.0
}

pub(super) fn noise(point: Vector) -> f32 {
    let cell = point.map(f32::floor);
    let [x, y, z] = cell.map(|v| v as i32);
    let [tx, ty, tz] = sub(point, cell).map(|t| smooth(0.0, 1.0, t));
    let mix = |a: f32, b: f32, t: f32| a + t * (b - a);
    let row = |j, k| mix(hash_cell([x, j, k]), hash_cell([x + 1, j, k]), tx);
    let plane = |k| mix(row(y, k), row(y + 1, k), ty);
    mix(plane(z), plane(z + 1), tz).clamp(0.0, 1.0)
}

pub(super) fn polar([x, y, z]: Vector) -> Vector {
    let angle = if x == 0.0 && y == 0.0 { 0.0 } else { y.atan2(x) / std::f32::consts::TAU };
    [(x * x + y * y).sqrt(), angle - angle.floor(), z]
}

pub(super) fn cartesian([radius, turns, z]: Vector) -> Vector {
    let (sin, cos) = ((turns - turns.floor()) * std::f32::consts::TAU).sin_cos();
    [radius * cos, radius * sin, z]
}

pub(super) fn fractal(mut p: Vector) -> f32 {
    let mut sum = 8.0 * noise(p);
    for gain in [4.0, 2.0, 1.0] {
        p = [2.0 * p[1] + 19.0, 2.0 * p[2] + 31.0, 2.0 * p[0] + 47.0];
        sum += gain * noise(p);
    }
    (sum / 15.0).clamp(0.0, 1.0)
}
