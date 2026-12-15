use super::{Image, Light, Triangle, raster};
use craft_field::{
    Field,
    formation::{Formation, Solid},
};
use std::f32::consts::TAU;

fn unit_mesh(kind: Solid, mut triangle: impl FnMut([[f32; 3]; 3])) {
    if kind == Solid::Cube {
        for axis in 0..3 {
            for side in [-0.5, 0.5] {
                let point = |a, b| {
                    let mut v = [side; 3];
                    v[(axis + 1) % 3] = a;
                    v[(axis + 2) % 3] = b;
                    v
                };
                let a = point(-0.5, -0.5);
                let b = point(0.5, -0.5);
                let c = point(0.5, 0.5);
                let d = point(-0.5, 0.5);
                triangle([a, b, c]);
                triangle([a, c, d]);
            }
        }
        return;
    }
    let top = [0.0, -0.5, 0.0];
    let bottom = [0.0, 0.5, 0.0];
    let circle = |i: usize, y, radius: f32| {
        let (s, c) = (i as f32 * TAU / 8.0).sin_cos();
        [radius * c, y, radius * s]
    };
    let (height, radius) = if kind == Solid::Sphere { (0.25, 0.4330127) } else { (0.5, 0.5) };
    for i in 0..8 {
        let a = circle(i, height, radius);
        let b = circle(i + 1, height, radius);
        triangle([bottom, b, a]);
        if kind == Solid::Cone {
            triangle([a, b, top]);
        } else {
            let c = circle(i + 1, -height, radius);
            let d = circle(i, -height, radius);
            triangle([a, b, c]);
            triangle([c, d, a]);
            triangle([d, c, top]);
        }
    }
}

/// A bounded faceted preview with a fixed perspective camera. The editor uses its own camera and materials.
pub fn sample(layout: &Formation, field: Option<&Field>, orbit: f32) -> Result<Image, String> {
    sample_at(layout, field, orbit, 0.0)
}

/// Draw one pose of a timed Formation using the same evaluator as the native keys.
pub fn sample_at(layout: &Formation, field: Option<&Field>, orbit: f32, time: f32) -> Result<Image, String> {
    sample_until(layout, field, orbit, time, || false)
}

/// Draw an admitted layout with a request-scoped stop signal.
pub fn sample_until(layout: &Formation, field: Option<&Field>, orbit: f32, time: f32, stopped: impl Fn() -> bool) -> Result<Image, String> {
    if !(-180.0..=180.0).contains(&orbit) {
        return Err("Choose a view angle within ±180 degrees.".into());
    }
    let points = layout.at(field, time)?;
    draw(layout, orbit, &points, stopped)
}

pub fn sample_simulation(
    layout: &Formation,
    field: Option<&Field>,
    simulation: craft_field::motion::Simulation,
    orbit: f32,
    sample: usize,
    stopped: impl Fn() -> bool,
) -> Result<Image, String> {
    if sample >= Formation::SAMPLES || !(-180.0..=180.0).contains(&orbit) {
        return Err("Choose a valid orbit and motion sample.".into());
    }
    let poses = simulation.poses(layout, field, &stopped)?;
    if stopped() {
        return Err("Simulation cancelled.".into());
    }
    let n = layout.count as usize;
    draw(layout, orbit, &poses[sample * n..(sample + 1) * n], stopped)
}

fn draw(layout: &Formation, orbit: f32, points: &[craft_field::formation::Instance], stopped: impl Fn() -> bool) -> Result<Image, String> {
    const TRIANGLES: usize = Formation::LIMIT as usize * 32;
    if points.len() > usize::from(Formation::LIMIT) {
        return Err("Too many Formation objects for a preview.".into());
    }
    let (sin, cos) = orbit.to_radians().sin_cos();
    let mut mesh = Vec::with_capacity(32);
    unit_mesh(layout.shape, |triangle| mesh.push(triangle));
    let mut triangles = Vec::with_capacity(points.len() * mesh.len());
    for instance in points {
        if stopped() {
            return Err("Preview cancelled.".into());
        }
        let [(sx, cx), (sy, cy), (sz, cz)] = instance.angles.map(|a| a.to_radians().sin_cos());
        let vertex = |v: [f32; 3]| {
            let [x, y, z] = v.map(|c| c * instance.size);
            let (y, z) = (y * cx - z * sx, y * sx + z * cx);
            let (x, z) = (x * cy + z * sy, -x * sy + z * cy);
            let (x, y) = (x * cz - y * sz, x * sz + y * cz);
            let (x, y, z) = (x + instance.center[0], y + instance.center[1], z + instance.center[2]);
            [x * cos + z * sin, -y, 1.1 + layout.size - x * sin + z * cos]
        };
        for tri in &mesh {
            triangles.push(Triangle { vertices: tri.map(vertex), albedo: instance.color });
        }
    }
    let light = Light { direction: [0.5, -0.8, 0.6], color: [0.8; 3], ambient: 0.28 };
    raster([256, 256], &triangles, light, [21, 25, 37], TRIANGLES, stopped).map_err(|e| format!("Could not draw this sample. {e:?}"))
}
