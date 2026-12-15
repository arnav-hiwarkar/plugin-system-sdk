//! Tiny CPU mesh renderer: a pinhole camera at the origin looking down +z with a 90 degree
//! field of view, flat Lambert shading under one directional light, and a per-pixel depth buffer.
//! Limits: no clipping (a vertex nearer than `NEAR` or farther than `FAR` is refused), no
//! textures, shadows, anti-aliasing or smooth normals; one sample per pixel centre.

pub mod formation;

pub const NEAR: f32 = 0.1;
pub const FAR: f32 = 100.0;
const MAX_SIDE: usize = 256;
const MAX_TRIANGLES: usize = 1024;

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    Layout,
    TooManyTriangles,
    RasterBudget,
    Cancelled,
    NonFinite,
    OutOfDepth(usize),
    Degenerate(usize),
    InvalidMaterial(usize),
    InvalidLight,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Triangle {
    pub vertices: [[f32; 3]; 3],
    /// Linear albedo per channel in [0, 1].
    pub albedo: [f32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    /// Direction the light travels; need not be normalised but must be non-zero.
    pub direction: [f32; 3],
    /// Linear colour per channel in [0, 4].
    pub color: [f32; 3],
    /// Ambient term in [0, 1].
    pub ambient: f32,
}

#[derive(Debug, PartialEq)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<[u8; 3]>,
    /// Index of the triangle that won the depth test, per pixel.
    pub owner: Vec<Option<usize>>,
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn finite(v: &[f32]) -> bool {
    v.iter().all(|c| c.is_finite())
}

pub fn render(width: usize, height: usize, triangles: &[Triangle], light: Light, background: [u8; 3]) -> Result<Image, Refusal> {
    raster([width, height], triangles, light, background, MAX_TRIANGLES, || false)
}

fn raster(
    size: [usize; 2],
    triangles: &[Triangle],
    light: Light,
    background: [u8; 3],
    limit: usize,
    stopped: impl Fn() -> bool,
) -> Result<Image, Refusal> {
    let [width, height] = size;
    if !(1..=MAX_SIDE).contains(&width) || !(1..=MAX_SIDE).contains(&height) {
        return Err(Refusal::Layout);
    }
    if triangles.len() > limit {
        return Err(Refusal::TooManyTriangles);
    }
    if !finite(&light.direction) || !finite(&light.color) || !light.ambient.is_finite() {
        return Err(Refusal::NonFinite);
    }
    let light_len = dot(light.direction, light.direction).sqrt();
    if light_len < 1e-6 || !light.color.iter().all(|c| (0.0..=4.0).contains(c)) || !(0.0..=1.0).contains(&light.ambient) {
        return Err(Refusal::InvalidLight);
    }
    let to_light = light.direction.map(|c| -c / light_len);
    let mut rgb = vec![background; width * height];
    let mut owner = vec![None; width * height];
    // Stores 1/z; larger is nearer, 0 is empty.
    let mut inv_depth = vec![0.0f32; width * height];
    let (w, h) = (width as f32, height as f32);
    let mut remaining = MAX_TRIANGLES * MAX_SIDE * MAX_SIDE;
    for (index, tri) in triangles.iter().enumerate() {
        if stopped() {
            return Err(Refusal::Cancelled);
        }
        if !finite(tri.vertices.as_flattened()) || !finite(&tri.albedo) {
            return Err(Refusal::NonFinite);
        }
        if !tri.albedo.iter().all(|c| (0.0..=1.0).contains(c)) {
            return Err(Refusal::InvalidMaterial(index));
        }
        if !tri.vertices.iter().all(|v| (NEAR..=FAR).contains(&v[2])) {
            return Err(Refusal::OutOfDepth(index));
        }
        let [a, b, c] = tri.vertices;
        let normal = cross(sub(b, a), sub(c, a));
        let area3 = dot(normal, normal).sqrt();
        if area3 < 1e-9 {
            return Err(Refusal::Degenerate(index));
        }
        // Two-sided flat Lambert.
        let lambert = (dot(normal, to_light) / area3).abs();
        let shade: [u8; 3] = std::array::from_fn(|k| {
            let lit = tri.albedo[k] * (light.ambient + lambert * light.color[k]);
            (lit.clamp(0.0, 1.0) * 255.0).round() as u8
        });
        let screen = tri.vertices.map(|v| [(v[0] / v[2] * 0.5 + 0.5) * w, (0.5 - v[1] / v[2] * 0.5) * h, 1.0 / v[2]]);
        let edge = |p: [f32; 3], q: [f32; 3], x: f32, y: f32| (q[0] - p[0]) * (y - p[1]) - (q[1] - p[1]) * (x - p[0]);
        let area = edge(screen[0], screen[1], screen[2][0], screen[2][1]);
        if area.abs() < 1e-9 {
            continue; // Edge-on to the camera: covers no pixel centres.
        }
        let min_x = screen.iter().map(|s| s[0]).fold(f32::INFINITY, f32::min).floor().max(0.0) as usize;
        let max_x = (screen.iter().map(|s| s[0]).fold(f32::NEG_INFINITY, f32::max).ceil().max(0.0) as usize).min(width);
        let min_y = screen.iter().map(|s| s[1]).fold(f32::INFINITY, f32::min).floor().max(0.0) as usize;
        let max_y = (screen.iter().map(|s| s[1]).fold(f32::NEG_INFINITY, f32::max).ceil().max(0.0) as usize).min(height);
        let visits = max_x.saturating_sub(min_x) * max_y.saturating_sub(min_y);
        remaining = remaining.checked_sub(visits).ok_or(Refusal::RasterBudget)?;
        for py in min_y..max_y {
            for px in min_x..max_x {
                let (x, y) = (px as f32 + 0.5, py as f32 + 0.5);
                let w0 = edge(screen[1], screen[2], x, y) / area;
                let w1 = edge(screen[2], screen[0], x, y) / area;
                let w2 = edge(screen[0], screen[1], x, y) / area;
                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                    continue;
                }
                // 1/z is affine in screen space, so barycentric interpolation is exact.
                let iz = w0 * screen[0][2] + w1 * screen[1][2] + w2 * screen[2][2];
                let i = py * width + px;
                if iz > inv_depth[i] {
                    inv_depth[i] = iz;
                    rgb[i] = shade;
                    owner[i] = Some(index);
                }
            }
        }
    }
    Ok(Image { width, height, rgb, owner })
}

fn demo_scene(far_albedo: [f32; 3]) -> Vec<Triangle> {
    vec![
        // Far, large, facing the camera.
        Triangle { vertices: [[-3.0, -2.0, 4.0], [3.0, -2.0, 4.0], [0.0, 2.5, 4.0]], albedo: far_albedo },
        // Near, small, tilted.
        Triangle { vertices: [[-0.8, -0.6, 2.0], [0.8, -0.6, 2.5], [0.0, 0.7, 2.2]], albedo: [0.9, 0.2, 0.1] },
    ]
}

/// Renders a 24x12 two-triangle scene, then changes material and light, and reports what changed.
pub fn demo() -> String {
    let head_on = Light { direction: [0.0, 0.0, 1.0], color: [1.0, 1.0, 1.0], ambient: 0.1 };
    let grazing = Light { direction: [1.0, 0.0, 0.1], color: [1.0, 0.9, 0.8], ambient: 0.1 };
    let bg = [16, 16, 24];
    let scene = demo_scene([0.2, 0.4, 0.9]);
    let base = render(24, 12, &scene, head_on, bg);
    let recolored = render(24, 12, &demo_scene([0.3, 0.8, 0.3]), head_on, bg);
    let relit = render(24, 12, &scene, grazing, bg);
    let (Ok(base), Ok(recolored), Ok(relit)) = (base, recolored, relit) else {
        return "scene demo: render refused".to_string();
    };
    let count = |img: &Image, t: usize| img.owner.iter().filter(|o| **o == Some(t)).count();
    let changed = |a: &Image, b: &Image| a.rgb.iter().zip(&b.rgb).filter(|(x, y)| x != y).count();
    let mut out = String::from("scene demo, 24x12 (F far, N near, . background):\n");
    for row in base.owner.chunks(base.width) {
        out.extend(row.iter().map(|o| match o {
            Some(0) => 'F',
            Some(_) => 'N',
            None => '.',
        }));
        out.push('\n');
    }
    let centre = base.rgb[6 * 24 + 12];
    out.push_str(&format!("far {} px, near {} px, centre pixel {:?} (near wins depth test)\n", count(&base, 0), count(&base, 1), centre));
    out.push_str(&format!("far material blue->green: {} px changed (= far coverage)\n", changed(&base, &recolored)));
    out.push_str(&format!("head-on -> grazing light: {} px changed, centre {:?} -> {:?}\n", changed(&base, &relit), centre, relit.rgb[6 * 24 + 12]));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIGHT: Light = Light { direction: [0.0, 0.0, 1.0], color: [1.0, 1.0, 1.0], ambient: 0.0 };

    fn quad_tri(z: f32, albedo: [f32; 3]) -> Triangle {
        Triangle { vertices: [[-z, -z, z], [z, -z, z], [0.0, z, z]], albedo }
    }

    #[test]
    fn nearer_triangle_wins_regardless_of_order() {
        let near = quad_tri(2.0, [1.0, 0.0, 0.0]);
        let far = quad_tri(5.0, [0.0, 0.0, 1.0]);
        let a = render(16, 16, &[near, far], LIGHT, [0; 3]).unwrap();
        let b = render(16, 16, &[far, near], LIGHT, [0; 3]).unwrap();
        assert_eq!(a.rgb, b.rgb);
        assert_eq!(a.rgb[8 * 16 + 8], [255, 0, 0]);
        // Interpenetrating: a tilted triangle is in front on one side only.
        let tilted = Triangle { vertices: [[-3.0, -3.0, 2.0], [3.0, -3.0, 6.0], [0.0, 3.0, 4.0]], albedo: [0.0, 1.0, 0.0] };
        let wall = quad_tri(4.0, [0.0, 0.0, 1.0]);
        let img = render(32, 32, &[wall, tilted], LIGHT, [0; 3]).unwrap();
        assert_eq!(img.owner[16 * 32 + 12], Some(1));
        assert_eq!(img.owner[16 * 32 + 20], Some(0));
    }

    #[test]
    fn material_change_only_touches_covered_pixels() {
        let a = render(16, 16, &[quad_tri(3.0, [0.5, 0.5, 0.5])], LIGHT, [9; 3]).unwrap();
        let b = render(16, 16, &[quad_tri(3.0, [0.5, 0.1, 0.5])], LIGHT, [9; 3]).unwrap();
        for i in 0..256 {
            assert_eq!(a.rgb[i] != b.rgb[i], a.owner[i].is_some());
        }
        assert!(a.owner.iter().any(Option::is_some));
    }

    #[test]
    fn light_direction_and_color_shade() {
        let tri = [quad_tri(3.0, [1.0, 1.0, 1.0])];
        let head_on = render(8, 8, &tri, LIGHT, [0; 3]).unwrap().rgb[4 * 8 + 4];
        let grazing = Light { direction: [1.0, 0.0, 1.0], ..LIGHT };
        let angled = render(8, 8, &tri, grazing, [0; 3]).unwrap().rgb[4 * 8 + 4];
        assert!(head_on.iter().zip(angled).all(|(h, a)| *h > a && a > 0));
        let warm = Light { color: [1.0, 0.5, 0.0], ..LIGHT };
        let [r, g, b] = render(8, 8, &tri, warm, [0; 3]).unwrap().rgb[4 * 8 + 4];
        assert!(r > g && g > b);
    }

    #[test]
    fn deterministic() {
        assert_eq!(demo(), demo());
        assert!(demo().contains("near wins"));
    }

    #[test]
    fn refuses_invalid_requests() {
        let ok = quad_tri(3.0, [0.5; 3]);
        assert_eq!(render(0, 4, &[ok], LIGHT, [0; 3]), Err(Refusal::Layout));
        assert_eq!(render(4, 257, &[ok], LIGHT, [0; 3]), Err(Refusal::Layout));
        assert_eq!(render(4, 4, &vec![ok; 1025], LIGHT, [0; 3]), Err(Refusal::TooManyTriangles));
        let mut nan = ok;
        nan.vertices[1][0] = f32::NAN;
        assert_eq!(render(4, 4, &[nan], LIGHT, [0; 3]), Err(Refusal::NonFinite));
        let mut behind = ok;
        behind.vertices[0][2] = -1.0;
        assert_eq!(render(4, 4, &[ok, behind], LIGHT, [0; 3]), Err(Refusal::OutOfDepth(1)));
        let flat = Triangle { vertices: [[0.0, 0.0, 2.0]; 3], albedo: [0.5; 3] };
        assert_eq!(render(4, 4, &[flat], LIGHT, [0; 3]), Err(Refusal::Degenerate(0)));
        assert_eq!(render(4, 4, &[quad_tri(3.0, [1.5, 0.0, 0.0])], LIGHT, [0; 3]), Err(Refusal::InvalidMaterial(0)));
        assert_eq!(render(4, 4, &[ok], Light { direction: [0.0; 3], ..LIGHT }, [0; 3]), Err(Refusal::InvalidLight));
        assert_eq!(render(4, 4, &[ok], Light { ambient: f32::INFINITY, ..LIGHT }, [0; 3]), Err(Refusal::NonFinite));
    }
}
