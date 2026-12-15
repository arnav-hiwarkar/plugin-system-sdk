//! Bounded SDR color transform. Evaluate the author's expression on a red-fastest lattice once.

use crate::{Field, Node};
use std::fmt::Write;

const EDGE: usize = 17;
const PLANE: usize = EDGE * EDGE;
const LAST: f32 = (EDGE - 1) as f32;

#[derive(Debug)]
pub struct Grade {
    table: Vec<[f32; 3]>,
}

fn input(i: usize) -> [f32; 3] {
    [i % EDGE, i / EDGE % EDGE, i / PLANE].map(|v| v as f32 / LAST)
}

impl Grade {
    /// Work in the host's normalized RGB encoding. Contrast pivots about 0.5.
    /// The field follows contrast and saturation. Strength mixes the entire correction with the original.
    pub fn bake(field: Option<&Field>, contrast: f32, saturation: f32, strength: f32) -> Result<Self, &'static str> {
        if !(0.0..=1.0).contains(&strength) || ![contrast, saturation].iter().all(|v| (0.0..=2.0).contains(v)) {
            return Err("Use grade strength in 0–1 and contrast and saturation in 0–2.");
        }
        if field.is_some_and(|f| f.nodes.contains(&Node::Position)) {
            return Err("A color grade can only read RGB.");
        }
        let mut kernel = field.map(|f| f.prepare(PLANE, EDGE)).transpose()?;
        let mut table = Vec::with_capacity(PLANE * EDGE);
        for b in 0..EDGE {
            let start = table.len();
            for i in start..start + PLANE {
                let [r, g, b] = input(i);
                let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                table.push([r, g, b].map(|v| {
                    let c = luma + saturation * (v - luma);
                    (0.5 + (c - 0.5) * contrast).clamp(0.0, 1.0)
                }));
            }
            if let Some(kernel) = &mut kernel {
                kernel.row(b, &mut table[start..])?;
            }
            if strength != 1.0 {
                for (i, point) in table[start..].iter_mut().enumerate() {
                    let original = input(start + i);
                    *point = std::array::from_fn(|c| original[c] + strength * (point[c] - original[c]));
                }
            }
        }
        Ok(Self { table })
    }

    /// Export data only. Every line is generated from bounded numbers and a fixed header.
    pub fn cube(&self) -> String {
        let mut text = String::with_capacity(24 + self.table.len() * 30);
        let _ = writeln!(text, "LUT_3D_SIZE {EDGE}");
        for [r, g, b] in &self.table {
            let _ = writeln!(text, "{r:.7} {g:.7} {b:.7}");
        }
        text
    }

    /// Sample straight RGB8 by trilinear interpolation, leaving opacity to the host.
    pub fn rgb8(&self, pixel: [u8; 3]) -> [u8; 3] {
        let coord = pixel.map(|v| f32::from(v) * (LAST / 255.0));
        let base = coord.map(|v| (v as usize).min(EDGE - 2));
        let [x, y, z] = std::array::from_fn(|i| coord[i] - base[i] as f32);
        let i = base[0] + base[1] * EDGE + base[2] * PLANE;
        let lerp = |a: [f32; 3], b: [f32; 3], t: f32| std::array::from_fn(|c| a[c] + t * (b[c] - a[c]));
        let line = |j: usize| lerp(self.table[j], self.table[j + 1], x);
        let plane = |j: usize| lerp(line(j), line(j + EDGE), y);
        lerp(plane(i), plane(i + PLANE), z).map(|v| (v * 255.0).round() as u8)
    }
}
