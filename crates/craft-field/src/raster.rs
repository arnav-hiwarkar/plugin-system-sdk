use super::{Node, Vector};

/// Read-only inputs from a single selected RGB8 raster. Source and selection cover
/// the bounded rectangle. Mean and optional brush coverage cover the current row.
#[derive(Clone, Copy)]
pub struct RasterRow<'a> {
    pub source: &'a [[u8; 4]],
    pub selection: &'a [u8],
    pub mean: &'a [[u8; 3]],
    pub brush: Option<&'a [u8]>,
}

impl RasterRow<'_> {
    pub(super) fn valid(&self, width: usize, height: usize, mean: bool) -> bool {
        self.source.len() == width * height
            && self.selection.len() == self.source.len()
            && (self.mean.len() == width || (!mean && self.mean.is_empty()))
            && self.brush.is_none_or(|r| r.len() == width)
    }

    pub(super) fn read(&self, node: Node, y: usize, left: usize, width: usize, out: &mut [Vector]) -> Result<(), &'static str> {
        let start = y * width + left;
        const SCALE: f32 = 1.0 / 255.0;
        match node {
            Node::Original => {
                for (pixel, &[r, g, b, _]) in out.iter_mut().zip(&self.source[start..]) {
                    *pixel = [r, g, b].map(|v| f32::from(v) * SCALE);
                }
            }
            Node::Mean => {
                for (pixel, rgb) in out.iter_mut().zip(&self.mean[left..]) {
                    *pixel = rgb.map(|v| f32::from(v) * SCALE);
                }
            }
            Node::Detail => {
                for (i, pixel) in out.iter_mut().enumerate() {
                    let p = self.source[start + i];
                    let avg = self.mean[left + i];
                    *pixel = std::array::from_fn(|c| (f32::from(p[c]) - f32::from(avg[c])) * SCALE);
                }
            }
            Node::Coverage => {
                for (i, pixel) in out.iter_mut().enumerate() {
                    *pixel =
                        [self.selection[start + i], self.brush.map_or(255, |r| r[left + i]), self.source[start + i][3]].map(|v| f32::from(v) * SCALE);
                }
            }
            Node::Slope => {
                let luma = |p: [u8; 4]| (0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])) * SCALE;
                for (i, pixel) in out.iter_mut().enumerate() {
                    let index = start + i;
                    let x = left + i;
                    let center = luma(self.source[index]);
                    let difference = |j: usize| {
                        let p = self.source[j];
                        let weight = u16::from(p[3]) * u16::from(self.selection[j]);
                        (luma(p) - center) * f32::from(weight) * (0.5 / 65025.0)
                    };
                    let dx = if x == 0 { 0.0 } else { difference(index - 1) } - if x + 1 == width { 0.0 } else { difference(index + 1) };
                    let dy = if index + width >= self.source.len() { 0.0 } else { difference(index + width) }
                        - if y == 0 { 0.0 } else { difference(index - width) };
                    *pixel = [dx, dy, 1.0];
                }
            }
            _ => return Err("Expected a raster input."),
        }
        Ok(())
    }
}
