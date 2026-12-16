//! Bounded geometry without materials, external resources or file access.
type Point = [f64; 3];

/// Local geometry only. No source names, paths or original OBJ records are retained.
#[derive(Clone, Debug)]
pub struct ObjMesh {
    pub(crate) vertices: Vec<Point>,
    pub(crate) faces: Vec<Vec<usize>>,
}

pub(crate) fn sub(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] - b[i])
}

pub(crate) fn dot(a: Point, b: Point) -> f64 {
    a.into_iter().zip(b).map(|(x, y)| x * y).sum()
}

pub(crate) fn normal(a: Point, b: Point, c: Point) -> Point {
    let [x, y, z] = sub(b, a);
    let [u, v, w] = sub(c, a);
    [y * w - z * v, z * u - x * w, x * v - y * u]
}

fn face_valid(points: &[Point], indices: &[usize]) -> bool {
    let [a, b, c] = [indices[0], indices[1], indices[2]].map(|i| points[i]);
    let n = normal(a, b, c);
    let length = dot(n, n).sqrt();
    if length == 0.0 {
        return false;
    }
    if indices.len() == 3 {
        return true;
    }
    let d = points[indices[3]];
    let diagonal = sub(c, a);
    dot(n, sub(d, a)).abs() <= 1e-6 * length * dot(diagonal, diagonal).sqrt()
        && [normal(b, c, d), normal(c, d, a), normal(d, a, b)].into_iter().all(|m| dot(n, m) > 0.0)
}

impl ObjMesh {
    pub const MAX_BYTES: usize = 256 * 1024;
    pub const MAX_VERTICES: usize = 4096;
    pub const MAX_FACES: usize = 4096;

    /// Parse finite XYZ vertices and triangles or convex planar quads using bare indices.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > Self::MAX_BYTES {
            return Err("Use an OBJ up to 256 KiB.".into());
        }
        Self::decode(bytes).map_err(|(row, e)| if row == 0 { e.to_string() } else { format!("OBJ line {row}. {e}") })
    }
    fn decode(bytes: &[u8]) -> Result<Self, (usize, &'static str)> {
        if !bytes.is_ascii() || bytes.iter().any(|b| b.is_ascii_control() && !matches!(*b, b'\t' | b'\r' | b'\n')) {
            return Err((0, "Use an ASCII OBJ without binary data."));
        }
        let text = std::str::from_utf8(bytes).map_err(|_| (0, "Use ASCII OBJ text."))?;
        let mut mesh = Self { vertices: Vec::new(), faces: Vec::new() };
        for (row, line) in text.lines().enumerate() {
            mesh.record(line).map_err(|e| (row + 1, e))?;
        }
        if mesh.faces.is_empty() {
            return Err((0, "Include at least one triangle or convex quad."));
        }
        Ok(mesh)
    }

    fn record(&mut self, line: &str) -> Result<(), &'static str> {
        if line.len() > 1024 || line.contains('\r') {
            return Err("Use lines up to 1024 bytes with LF or CRLF endings.");
        }
        let mut words = line.split_once('#').map_or(line, |(body, _)| body).split_ascii_whitespace();
        match words.next() {
            None | Some("o" | "g" | "s") => {}
            Some("v") => {
                if self.vertices.len() >= Self::MAX_VERTICES {
                    return Err("Use at most 4096 vertices.");
                }
                let mut point = [0.0; 3];
                for value in &mut point {
                    *value = words
                        .next()
                        .and_then(|s| s.parse::<f64>().ok())
                        .filter(|x| x.abs() <= 1e6)
                        .ok_or("Supply three finite coordinates within ±1000000.")?;
                }
                if words.next().is_some() {
                    return Err("Use XYZ only. Remove vertex weights and colors.");
                }
                self.vertices.push(point);
            }
            Some("f") => {
                if self.faces.len() >= Self::MAX_FACES {
                    return Err("Use at most 4096 faces.");
                }
                let mut face = Vec::with_capacity(4);
                let count = self.vertices.len() as i64;
                for token in words {
                    if face.len() == 4 {
                        return Err("Triangulate polygons with more than four corners.");
                    }
                    let raw = token.parse::<i64>().map_err(|_| "Use bare vertex indices without texture or normal references.")?;
                    let index = if raw < 0 { count + raw } else { raw - 1 };
                    if !(0..count).contains(&index) {
                        return Err("Reference a previously declared vertex with a nonzero index.");
                    }
                    face.push(index as usize);
                }
                if face.len() < 3 || !face_valid(&self.vertices, &face) {
                    return Err("Use a nondegenerate triangle or a convex planar quad with corners in perimeter order.");
                }
                self.faces.push(face);
            }
            Some(_) => return Err("Export geometry only. Use v and f records without materials, resources, UVs or normals."),
        }
        Ok(())
    }
}

/// Compact local-space geometry with consistent winding and zero-based indices.
/// The longest bounding-box edge has length one. Unreferenced points are discarded.
#[derive(Clone, Debug, PartialEq)]
pub struct Mesh {
    pub vertices: Vec<[f32; 3]>,
    pub triangles: Vec<[u16; 3]>,
}
impl Mesh {
    pub const MAX_BYTES: usize = 512 * 1024;
    pub const MAX_VERTICES: usize = ObjMesh::MAX_VERTICES;
    pub const MAX_TRIANGLES: usize = ObjMesh::MAX_FACES * 2;

    /// Read an explicitly selected ASCII OBJ and triangulate its convex quads.
    pub fn parse(bytes: &[u8]) -> Result<Self, &'static str> {
        if bytes.len() > Self::MAX_BYTES {
            return Err("Choose a mesh of at most 512 KiB.");
        }
        let obj = ObjMesh::decode(bytes).map_err(|(_, reason)| reason)?;
        let mut map = vec![u16::MAX; obj.vertices.len()];
        let mut low = [f64::INFINITY; 3];
        let mut high = [f64::NEG_INFINITY; 3];
        for &i in obj.faces.iter().flatten() {
            if map[i] != u16::MAX {
                continue;
            }
            map[i] = 0;
            for (axis, v) in obj.vertices[i].iter().copied().enumerate() {
                low[axis] = low[axis].min(v);
                high[axis] = high[axis].max(v);
            }
        }
        let extent = sub(high, low);
        let span = extent.into_iter().fold(0., f64::max);
        if !span.is_normal() {
            return Err("Rescale the mesh before importing.");
        }
        let mut vertices: Vec<[f32; 3]> = Vec::with_capacity(map.len());
        for (i, index) in map.iter_mut().enumerate() {
            if *index == u16::MAX {
                continue;
            }
            *index = vertices.len() as u16;
            vertices.push(std::array::from_fn(|j| (((obj.vertices[i][j] - low[j]) - extent[j] * 0.5) / span) as f32));
        }
        let mut triangles = Vec::with_capacity(obj.faces.len());
        for face in &obj.faces {
            for pair in face[1..].windows(2) {
                let indices = [map[face[0]], map[pair[0]], map[pair[1]]];
                let [a, b, c] = indices.map(|i| vertices[usize::from(i)].map(f64::from));
                let n = normal(a, b, c);
                if dot(n, n) < 1e-24 {
                    return Err("Simplify the mesh. A triangle is too small at rendering precision.");
                }
                triangles.push(indices);
            }
        }
        Ok(Self { vertices, triangles })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn geometry_ignores_unused_extent_and_preserves_winding() {
        let m = Mesh::parse(b"v 999 0 0\nv 2 1 0\nv 6 1 0\nv 6 3 0\nv 2 3 0\nf -4 -3 -2 -1").unwrap();
        assert_eq!(m.vertices.len(), 4);
        assert_eq!(m.vertices[2], [0.5, 0.25, 0.]);
        assert_eq!(m.triangles, [[0, 1, 2], [0, 2, 3]]);
    }
    #[test]
    fn rejects_external_resources_and_collapsed_faces() {
        let base = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";
        for tail in [b"mtllib local.mtl".as_slice(), b"f 1 1 2", b"v 0.0000000000000001 0 0\nf 1 4 3"] {
            assert!(Mesh::parse(&[base.as_slice(), tail].concat()).is_err());
        }
    }
}
