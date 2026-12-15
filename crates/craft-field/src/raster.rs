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
        match node {
            Node::Original => {
                for (pixel, &[r, g, b, _]) in out.iter_mut().zip(&self.source[start..]) {
                    *pixel = [r, g, b].map(|v| f32::from(v) / 255.0);
                }
            }
            Node::Mean => {
                for (pixel, rgb) in out.iter_mut().zip(&self.mean[left..]) {
                    *pixel = rgb.map(|v| f32::from(v) / 255.0);
                }
            }
            Node::Detail => {
                for (i, pixel) in out.iter_mut().enumerate() {
                    let p = self.source[start + i];
                    let avg = self.mean[left + i];
                    *pixel = std::array::from_fn(|c| (f32::from(p[c]) - f32::from(avg[c])) / 255.0);
                }
            }
            Node::Coverage => {
                for (i, pixel) in out.iter_mut().enumerate() {
                    *pixel =
                        [self.selection[start + i], self.brush.map_or(255, |r| r[left + i]), self.source[start + i][3]].map(|v| f32::from(v) / 255.0);
                }
            }
            Node::Slope => {
                let luma = |p: [u8; 4]| (0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])) / 255.0;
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

impl RasterRow<'_> {
    pub const MAX_OFFSET: f32 = 64.0;

    pub(super) fn offset(&self, width: usize, height: usize, x: usize, y: usize, [dx, dy, _]: Vector) -> Vector {
        let index = y * width + x;
        let [r, g, b, alpha] = self.source[index];
        if alpha == 0 || self.selection[index] == 0 {
            return [0.0; 3];
        }
        let base = [r, g, b].map(f32::from);
        let dx = dx.clamp(-Self::MAX_OFFSET, Self::MAX_OFFSET);
        let dy = -dy.clamp(-Self::MAX_OFFSET, Self::MAX_OFFSET);
        let x0 = dx.floor();
        let y0 = dy.floor();
        let (fx, fy) = (dx - x0, dy - y0);
        let mut value = base;
        for (row, wy) in [(y0 as isize, 1.0 - fy), (y0 as isize + 1, fy)] {
            if wy == 0.0 {
                continue;
            }
            let Some(sy) = y.checked_add_signed(row).filter(|&v| v < height) else { continue };
            for (col, wx) in [(x0 as isize, 1.0 - fx), (x0 as isize + 1, fx)] {
                if wx == 0.0 || (row == 0 && col == 0) {
                    continue;
                }
                let Some(sx) = x.checked_add_signed(col).filter(|&v| v < width) else { continue };
                let j = sy * width + sx;
                let coverage = u16::from(self.selection[j]) * u16::from(self.source[j][3]);
                if coverage == 0 {
                    continue;
                }
                let weight = wx * wy * (f32::from(coverage) * (1.0 / 65025.0));
                for c in 0..3 {
                    value[c] += weight * (f32::from(self.source[j][c]) - base[c]);
                }
            }
        }
        value.map(|v| (v / 255.0).clamp(0.0, 1.0))
    }
}

impl RasterRow<'_> {
    /// A transparent donor leaves the target color intact. The final mask is applied once by the adapter.
    pub(super) fn reference(&self, layer: &[[u8; 4]], node: Node, start: usize, out: &mut [Vector]) {
        for (i, value) in out.iter_mut().enumerate() {
            let j = start + i;
            let target = self.source[j];
            if self.selection[j] == 0 || target[3] == 0 {
                *value = [0.0; 3];
                continue;
            }
            let donor = layer[j];
            let a = f32::from(donor[3]) / 255.0;
            if matches!(node, Node::RefAlpha | Node::SecondAlpha) {
                *value = [a; 3];
            } else if donor[3] == 0 {
                *value = std::array::from_fn(|c| f32::from(target[c]) / 255.0);
            } else {
                *value = std::array::from_fn(|c| {
                    let next = f32::from(donor[c]) / 255.0;
                    if donor[3] == 255 {
                        return next;
                    }
                    let base = f32::from(target[c]) / 255.0;
                    base + (next - base) * a
                });
            }
        }
    }
}
