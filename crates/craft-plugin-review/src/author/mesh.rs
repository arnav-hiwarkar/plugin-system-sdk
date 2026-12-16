use crate::{
    Draft, Op, Settings,
    recipe::{Formation, Simulation, Solid},
};
use std::collections::BTreeSet;

type Point = [f64; 3];

/// Placement of native solids on a geometry-only OBJ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeshPlacement {
    /// One center per referenced vertex, in declaration order.
    Vertices,
    /// One center per undirected polygon edge, in index order.
    Edges,
    /// A deterministic, area-weighted sample of the triangulated faces.
    Surface(u8),
}

pub use crate::geometry::ObjMesh;
use crate::geometry::{dot, normal, sub};
impl ObjMesh {
    /// Two initial blocks, four per additional point and three for scale.
    pub const MAX_SOLIDS: u8 = 31;

    fn surface(&self, count: u8) -> Result<Vec<Point>, String> {
        if !(1..=Self::MAX_SOLIDS).contains(&count) {
            return Err("Choose 1 to 31 surface samples.".into());
        }
        let mut triangles = Vec::new();
        let mut total = 0.0;
        for face in &self.faces {
            for pair in face[1..].windows(2) {
                let [a, b, c] = [face[0], pair[0], pair[1]].map(|i| self.vertices[i]);
                let n = normal(a, b, c);
                total += dot(n, n).sqrt();
                triangles.push((total, a, b, c));
            }
        }
        let mut samples = Vec::with_capacity(usize::from(count));
        for i in 0..count {
            let t = f64::from(i) + 0.5;
            let target = total * t / f64::from(count);
            let k = triangles.partition_point(|(end, ..)| *end <= target);
            let (_, a, b, c) = triangles.get(k).ok_or("Rescale the mesh before sampling.")?;
            let u = (t * 0.7548776662466927).fract().sqrt();
            let v = (t * 0.5698402909980532).fract();
            samples.push(std::array::from_fn(|j| (1.0 - u) * a[j] + u * ((1.0 - v) * b[j] + v * c[j])));
        }
        Ok(samples)
    }

    fn positions(&self, placement: MeshPlacement) -> Result<Vec<[f32; 3]>, String> {
        let used: BTreeSet<_> = self.faces.iter().flatten().copied().collect();
        let mut low = [f64::INFINITY; 3];
        let mut high = [f64::NEG_INFINITY; 3];
        for &i in &used {
            for (j, x) in self.vertices[i].into_iter().enumerate() {
                low[j] = low[j].min(x);
                high[j] = high[j].max(x);
            }
        }
        let span = sub(high, low).into_iter().fold(0.0, f64::max);
        let points: Vec<Point> = match placement {
            MeshPlacement::Vertices => used.into_iter().map(|i| self.vertices[i]).collect(),
            MeshPlacement::Edges => {
                let mut edges = BTreeSet::new();
                for face in &self.faces {
                    for (&i, &j) in face.iter().zip(face.iter().cycle().skip(1)) {
                        edges.insert((i.min(j), i.max(j)));
                    }
                }
                edges.into_iter().map(|(i, j)| std::array::from_fn(|k| (self.vertices[i][k] + self.vertices[j][k]) * 0.5)).collect()
            }
            MeshPlacement::Surface(n) => self.surface(n)?,
        };
        if points.len() > usize::from(Self::MAX_SOLIDS) {
            return Err(format!("Found {} centers. Simplify to 31 or fewer, or choose --surface 31.", points.len()));
        }
        Ok(points
            .into_iter()
            .map(|p| {
                std::array::from_fn(|j| {
                    let offset = ((p[j] - low[j]) - (high[j] - low[j]) * 0.5) / span;
                    (0.5 + if j == 1 { -offset } else { offset }).clamp(0.0, 1.0) as f32
                })
            })
            .collect())
    }

    /// Build editable Formation source and check the initial layout or all simulated poses.
    /// Return false from current to cancel the build.
    pub fn draft(&self, id: &str, placement: MeshPlacement, simulation: Option<Simulation>, current: impl Fn() -> bool) -> Result<Draft, String> {
        let check = || if current() { Ok(()) } else { Err("Mesh authoring cancelled.") };
        check()?;
        let points = self.positions(placement)?;
        let layout =
            Formation { shape: Solid::Sphere, count: points.len() as u8, size: 0.065, spread: 0.72, depth: 0.72, twist: 0.0, ..Formation::default() };
        let mut draft = Draft::build_program(id, [1, 0, 0], Settings::Formation(layout), |p| {
            let order = p.apply(Op::Source, [])?;
            let mut position = p.vector(points[0])?;
            for (i, &point) in points.iter().enumerate().skip(1) {
                check()?;
                let threshold = p.scalar((i as f32 - 0.5) / (points.len() - 1) as f32)?;
                let select = p.apply(Op::Step, [threshold, order])?;
                let next = p.vector(point)?;
                position = p.apply(Op::Mix, [position, next, select])?;
            }
            let center = p.scalar(0.5)?;
            let scale = p.slider("Mesh scale", 1.0, 0.1..=1.0)?;
            p.apply(Op::Mix, [center, position, scale])
        })?;
        draft.simulation = simulation;
        let recipe = draft.recipe()?;
        if let Some(sim) = simulation {
            sim.poses(&layout, recipe.field.as_ref(), || !current())?;
        } else {
            layout.instances(recipe.field.as_ref())?;
        }
        check()?;
        Ok(draft)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recipe::Recipe;

    const ID: &str = "com.example.mesh";
    const LANTERN: &[u8] = include_bytes!("../../../../examples/mesh/lantern.obj");
    const FAN: &[u8] = include_bytes!("../../../../examples/mesh/fan.obj");

    fn packed(draft: &Draft) -> Recipe {
        let source = draft.source().unwrap();
        let package = Recipe::from_source(&source).unwrap().pack().unwrap();
        Recipe::fork(&package, "com.example.reopened").unwrap()
    }

    fn centers(draft: &Draft) -> Vec<[f32; 3]> {
        let recipe = packed(draft);
        let Settings::Formation(layout) = recipe.settings else { panic!() };
        layout.instances(recipe.field.as_ref()).unwrap().into_iter().map(|body| body.center).collect()
    }

    #[test]
    fn packed_vertices_preserve_aspect_depth_and_orientation_and_respond_to_scale() {
        let mesh = ObjMesh::read(b"v 999 99 99\nv -2 0 0\nv 2 0 0\nv 0 2 1\nf -3 -2 -1 # unused first point\r\n").unwrap();
        let mut draft = mesh.draft(ID, MeshPlacement::Vertices, None, || true).unwrap();
        let points = centers(&draft);
        assert_eq!(points.len(), 3);
        let [a, b, c] = [points[0], points[1], points[2]];
        assert!(a[0] < 0.0 && b[0] > 0.0 && c[1] < a[1] && c[2] > a[2]);
        assert!((b[0] - a[0] - 2.0 * (a[1] - c[1])).abs() < 1e-6);
        assert!((b[0] - a[0] - 4.0 * (c[2] - a[2])).abs() < 1e-6);
        draft.set_default(0, 0.5).unwrap();
        for (small, full) in centers(&draft).iter().flatten().zip(points.iter().flatten()) {
            assert!((small * 2.0 - full).abs() < 1e-6);
        }
    }

    #[test]
    fn edge_midpoints_include_the_closing_edge_once_and_exclude_quad_diagonals() {
        let mesh = ObjMesh::read(LANTERN).unwrap();
        let points = centers(&mesh.draft(ID, MeshPlacement::Edges, None, || true).unwrap());
        assert_eq!(points.len(), 20);
        assert_eq!(points.iter().filter(|p| p[1].abs() < 1e-6).count(), 4);
        assert!(points.iter().all(|p| p[0].abs() + p[2].abs() > 0.0));
    }

    #[test]
    fn surface_samples_follow_area_and_stay_inside_the_triangles() {
        let mesh = ObjMesh::read(b"v 0 0 0\nv 1 0 0\nv 0 1 0\nv 0 0 1\nv 3 0 1\nv 0 1 1\nf 1 2 3\nf 4 5 6").unwrap();
        let draft = mesh.draft(ID, MeshPlacement::Surface(20), None, || true).unwrap();
        let points = centers(&draft);
        assert_eq!(points.iter().filter(|p| p[2] < 0.0).count(), 5);
        for [x, y, z] in points {
            let width = if z < 0.0 { 1.0 } else { 3.0 };
            let u = (x / 0.24 + 1.5) / width;
            let v = 0.5 - y / 0.24;
            assert!(u > 0.0 && v > 0.0 && u + v < 1.0);
        }
    }

    #[test]
    fn maximum_surface_survives_packing_and_moves_under_gravity() {
        let mesh = ObjMesh::read(FAN).unwrap();
        let make = || mesh.draft(ID, MeshPlacement::Surface(ObjMesh::MAX_SOLIDS), Some(Simulation::default()), || true).unwrap();
        let draft = make();
        assert_eq!(draft.source().unwrap(), make().source().unwrap());
        let recipe = packed(&draft);
        let Settings::Formation(layout) = recipe.settings else { panic!() };
        let poses = recipe.simulation.unwrap().poses(&layout, recipe.field.as_ref(), || false).unwrap();
        let count = usize::from(layout.count);
        assert_eq!(poses.len(), Formation::SAMPLES * count);
        assert!(poses[count..2 * count].iter().zip(&poses[..count]).any(|(after, before)| after.center[1] > before.center[1]));
        assert!(mesh.draft(ID, MeshPlacement::Vertices, None, || false).is_err());
        for n in [0, ObjMesh::MAX_SOLIDS + 1] {
            assert!(mesh.draft(ID, MeshPlacement::Surface(n), None, || true).is_err());
        }
    }

    #[test]
    fn refuse_resources_bad_indices_and_invalid_geometry_even_after_valid_faces() {
        for record in [
            "mtllib color.mtl",
            "usemtl red",
            "call more.obj",
            "maplib image",
            "vt 0 0",
            "vn 0 1 0",
            "v NaN 1 0",
            "v 0 1 inf",
            "v 0 0 0 1",
            "v 0 0 1000001",
            "f 1 2",
            "f 0 2 3",
            "f 1 2 6",
            "f -6 2 3",
            "f 1/1 2/2 3/3",
            "f 1 1 3",
            "f 1 2 3 4 5",
            "f 1 3 2 4",
            "f 1 2 3 5",
            "f 1 2 3 6\nv 2 2 2",
        ] {
            let text = format!("v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nv 0 0 1\nf 1 2 3\n{record}");
            assert!(ObjMesh::read(text.as_bytes()).is_err(), "{record}");
        }
        assert!(ObjMesh::read(&[LANTERN, &vec![b' '; ObjMesh::MAX_BYTES]].concat()).is_err());
        assert!(ObjMesh::read(&[LANTERN, &b"f 1 2 3\n".repeat(ObjMesh::MAX_FACES)].concat()).is_err());
        assert!(ObjMesh::read(&[LANTERN, &b"v 1 2 3\n".repeat(ObjMesh::MAX_VERTICES)].concat()).is_err());
    }
}
