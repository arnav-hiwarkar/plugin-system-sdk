//! Finite, indexed surfaces in local model space. No expression evaluator.
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

/// Cell counts along U and V. Phase and twist are measured in turns.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Surface {
    WaveSheet { cells: [u8; 2], cycles: [u8; 2], amplitude: f32, phase: f32 },
    TwistedRibbon { cells: [u8; 2], width: f32, twist: f32, phase: f32 },
}

/// One normal and UV per vertex. Triangles face the U tangent crossed with V.
#[derive(Clone, Debug, PartialEq)]
pub struct SurfaceMesh {
    pub vertices: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub triangles: Vec<[u16; 3]>,
}

impl Surface {
    fn cells(&self) -> [u8; 2] {
        match *self {
            Self::WaveSheet { cells, .. } | Self::TwistedRibbon { cells, .. } => cells,
        }
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        let [cols, rows] = self.cells().map(usize::from);
        if cols == 0 || rows == 0 || (cols + 1) * (rows + 1) > 4096 || 2 * cols * rows > 8192 {
            return Err("Use positive cell counts within 4096 vertices and 8192 triangles.");
        }
        let phase = match *self {
            Self::WaveSheet { cycles, amplitude, phase, .. } => {
                let [x, y] = cycles.map(usize::from);
                if !(0.0..=0.5).contains(&amplitude) || 4 * x > cols || 4 * y > rows {
                    return Err("Use amplitude 0 to 0.5 and at least four cells per wave cycle.");
                }
                phase
            }
            Self::TwistedRibbon { width, twist, phase, .. } => {
                if !(0.01..=1.0).contains(&width) || !(-8.0..=8.0).contains(&twist) || twist.abs() * 8.0 > cols as f32 {
                    return Err("Use width 0.01 to 1 and up to eight turns with eight columns per turn.");
                }
                phase
            }
        };
        if !(-1.0..=1.0).contains(&phase) {
            return Err("Use a phase between -1 and 1 turns.");
        }
        Ok(())
    }

    /// Validate before allocating. A cancelled row discards the entire result.
    pub fn mesh(&self, cancelled: impl Fn() -> bool) -> Result<SurfaceMesh, &'static str> {
        self.validate()?;
        let check = || {
            if cancelled() { Err("Surface generation cancelled.") } else { Ok(()) }
        };
        check()?;
        let [cols, rows] = self.cells().map(u16::from);
        let stride = cols + 1;
        let count = usize::from(stride * (rows + 1));
        let mut mesh = SurfaceMesh {
            vertices: Vec::with_capacity(count),
            normals: Vec::with_capacity(count),
            uvs: Vec::with_capacity(count),
            triangles: Vec::with_capacity(usize::from(2 * cols * rows)),
        };
        for j in 0..=rows {
            check()?;
            let v = f32::from(j) / f32::from(rows);
            for i in 0..=cols {
                let u = f32::from(i) / f32::from(cols);
                let (position, normal) = self.sample(u, v);
                mesh.vertices.push(position);
                mesh.normals.push(normal);
                mesh.uvs.push([u, v]);
                if i < cols && j < rows {
                    let a = j * stride + i;
                    let b = a + stride;
                    mesh.triangles.extend([[a, a + 1, b], [b, a + 1, b + 1]]);
                }
            }
        }
        check()?;
        Ok(mesh)
    }

    fn sample(&self, u: f32, v: f32) -> ([f32; 3], [f32; 3]) {
        let (position, normal) = match *self {
            Self::WaveSheet { cycles, amplitude, phase, .. } => {
                let [x, y] = cycles.map(f32::from);
                let (sx, cx) = (TAU * (x * u + phase)).sin_cos();
                let (sy, cy) = (TAU * (y * v - phase)).sin_cos();
                let h = amplitude * 0.5;
                ([u - 0.5, v - 0.5, h * (sx + sy)], [-h * TAU * x * cx, -h * TAU * y * cy, 1.0])
            }
            Self::TwistedRibbon { width, twist, phase, .. } => {
                let r = width * (v - 0.5);
                let (s, c) = (TAU * (twist * u + phase)).sin_cos();
                ([u - 0.5, r * c, r * s], [-TAU * twist * r, -s, c])
            }
        };
        // The sheet has unit Z and the ribbon has a unit YZ projection.
        let length = normal.iter().map(|n| n * n).sum::<f32>().sqrt();
        (position, normal.map(|n| n / length))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(cells: [u8; 2], amplitude: f32) -> Surface {
        Surface::WaveSheet { cells, cycles: [1, 1], amplitude, phase: 0.0 }
    }

    fn ribbon(twist: f32) -> Surface {
        Surface::TwistedRibbon { cells: [64, 8], width: 1.0, twist, phase: 0.0 }
    }

    #[test]
    fn rejects_invalid_or_undersampled_grids_before_work() {
        for surface in [
            sheet([0, 4], 0.1),
            sheet([3, 4], 0.1),
            sheet([64, 63], 0.1),
            sheet([255, 255], 0.1),
            sheet([4, 4], f32::NAN),
            sheet([4, 4], 0.51),
            ribbon(f32::INFINITY),
            ribbon(-8.1),
            Surface::TwistedRibbon { cells: [7, 1], width: 0.5, twist: 1.0, phase: 0.0 },
            Surface::TwistedRibbon { cells: [8, 1], width: 0.0, twist: 1.0, phase: 0.0 },
            Surface::TwistedRibbon { cells: [8, 1], width: 0.5, twist: 1.0, phase: f32::NAN },
        ] {
            assert!(surface.mesh(|| panic!("invalid input reached generation")).is_err());
        }
    }

    #[test]
    fn bounded_indexed_geometry_and_unit_normals() {
        for surface in [sheet([63, 63], 0.5), ribbon(-8.0), ribbon(8.0)] {
            let mesh = surface.mesh(|| false).unwrap();
            let [x, y] = surface.cells().map(usize::from);
            let n = (x + 1) * (y + 1);
            assert_eq!(mesh.vertices.len(), n);
            assert_eq!(mesh.normals.len(), n);
            assert_eq!(mesh.uvs.len(), n);
            assert_eq!(mesh.triangles.len(), 2 * x * y);
            assert!(mesh.vertices.iter().flatten().all(|p| (-1.0..=1.0).contains(p)));
            assert!(mesh.uvs.iter().flatten().all(|p| (0.0..=1.0).contains(p)));
            assert_eq!(mesh.uvs[0], [0.0, 0.0]);
            assert_eq!(mesh.uvs[n - 1], [1.0, 1.0]);
            for normal in &mesh.normals {
                assert!((normal.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() < 1e-5);
            }
            for face in &mesh.triangles {
                let [a, b, c] = face.map(|i| mesh.vertices[usize::from(i)]);
                let edge = |p: [f32; 3]| [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
                let [i, j, k] = edge(b);
                let [l, m, o] = edge(c);
                let [nx, ny, nz] = mesh.normals[usize::from(face[0])];
                assert!((j * o - k * m) * nx + (k * l - i * o) * ny + (i * m - j * l) * nz > 0.0);
            }
        }
    }

    #[test]
    fn landmark_positions_and_repeatability() {
        let wave = sheet([4, 4], 0.5);
        let mesh = wave.mesh(|| false).unwrap();
        assert_eq!(mesh, wave.mesh(|| false).unwrap());
        assert_eq!(mesh.vertices[6], [-0.25, -0.25, 0.5]);
        assert_eq!(mesh.triangles[..2], [[0, 1, 5], [5, 1, 6]]);
        let band = ribbon(1.0).mesh(|| false).unwrap();
        assert!((band.vertices[16][2] + 0.5).abs() < 1e-6);
        assert_eq!(band.vertices[4 * 65 + 32], [0.0; 3]);
    }

    #[test]
    fn cancellation_before_during_and_after_rows() {
        for stop in [1, 4, 7] {
            let calls = std::cell::Cell::new(0);
            let result = sheet([4, 4], 0.1).mesh(|| {
                calls.set(calls.get() + 1);
                calls.get() == stop
            });
            assert_eq!(result, Err("Surface generation cancelled."));
            assert_eq!(calls.get(), stop);
        }
    }
}
