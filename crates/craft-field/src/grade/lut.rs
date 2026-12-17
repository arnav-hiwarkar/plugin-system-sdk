use super::{EDGE, PLANE, input, sample};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

const POINTS: usize = EDGE * PLANE;
const HEX: &[u8; 16] = b"0123456789abcdef";

/// An immutable 17³ red-fastest RGB lattice. Each normalized channel travels as four lowercase hex digits.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Lut(Arc<[[u16; 3]]>);

impl Lut {
    /// Resample a complete normalized red-fastest SDR grid once at author time.
    pub fn from_grid(edge: usize, points: &[[f32; 3]]) -> Result<Self, &'static str> {
        if !(2..=65).contains(&edge) || points.len() != edge.pow(3) {
            return Err("Supply a complete 3D table with 2 to 65 points per axis.");
        }
        if !points.iter().flatten().all(|v| (0.0..=1.0).contains(v)) {
            return Err("Use finite RGB values from 0 to 1.");
        }
        let packed = (0..POINTS)
            .map(|i| {
                let point = if edge == EDGE { points[i] } else { sample(edge, input(i).map(|x| x * (edge - 1) as f32), |j| points[j]) };
                point.map(|c| (c * f32::from(u16::MAX)).round() as u16)
            })
            .collect();
        Ok(Self(packed))
    }

    /// Return the quantized output for the seventeen neutral RGB values, black to white.
    pub fn diagonal(&self) -> [[f32; 3]; EDGE] {
        std::array::from_fn(|i| self.point(i * (PLANE + EDGE + 1)))
    }

    pub(super) fn point(&self, i: usize) -> [f32; 3] {
        self.0[i].map(|v| f32::from(v) / f32::from(u16::MAX))
    }
}

impl TryFrom<String> for Lut {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        if text.len() != POINTS * 12 {
            return Err("Use a 17³ RGB table with 16-bit channels.");
        }
        let mut table = Vec::with_capacity(POINTS);
        for rgb in text.as_bytes().as_chunks::<12>().0 {
            let mut point = [0u16; 3];
            for (dest, digits) in point.iter_mut().zip(rgb.as_chunks::<4>().0) {
                for &d in digits {
                    let nibble = match d {
                        b'0'..=b'9' => d - b'0',
                        b'a'..=b'f' => d - b'a' + 10,
                        _ => return Err("Use only lowercase hexadecimal digits for LUT channels."),
                    };
                    *dest = (*dest << 4) | u16::from(nibble);
                }
            }
            table.push(point);
        }
        Ok(Self(table.into()))
    }
}

impl From<Lut> for String {
    fn from(lut: Lut) -> String {
        let mut text = String::with_capacity(POINTS * 12);
        for &channel in lut.0.iter().flatten() {
            for shift in [12, 8, 4, 0] {
                text.push(char::from(HEX[usize::from((channel >> shift) & 15)]));
            }
        }
        text
    }
}
