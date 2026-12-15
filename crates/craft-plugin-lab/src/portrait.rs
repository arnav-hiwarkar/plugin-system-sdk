#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Layout,
    Radius,
    Gain,
    Mask,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Retouch {
    width: usize,
    low: Vec<[u8; 3]>,
    original: Vec<[u8; 3]>,
    mask: Vec<u8>,
    detail_gain: f32,
    tone_gain: f32,
}

fn low_band(width: usize, image: &[[u8; 3]], alpha: Option<&[u8]>, radius: usize) -> Vec<[u8; 3]> {
    let height = image.len() / width;
    let mut low = Vec::with_capacity(image.len());
    let mut columns = vec![[0u32; 4]; width];
    let weighted = |i: usize| {
        let [r, g, b] = image[i].map(u32::from);
        let weight = alpha.map_or(1, |a| u32::from(a[i]));
        [r * weight, g * weight, b * weight, weight]
    };
    let mut bottom = 0;
    for y in 0..height {
        let top = y.saturating_sub(radius);
        if top > 0 {
            for (x, sum) in columns.iter_mut().enumerate() {
                let pixel = weighted((top - 1) * width + x);
                for c in 0..4 {
                    sum[c] -= pixel[c];
                }
            }
        }
        while bottom < (y + radius + 1).min(height) {
            for (x, sum) in columns.iter_mut().enumerate() {
                let pixel = weighted(bottom * width + x);
                for c in 0..4 {
                    sum[c] += pixel[c];
                }
            }
            bottom += 1;
        }
        let mut row = [0u32; 4];
        let mut right = 0;
        for x in 0..width {
            let left = x.saturating_sub(radius);
            if left > 0 {
                for c in 0..4 {
                    row[c] -= columns[left - 1][c];
                }
            }
            while right < (x + radius + 1).min(width) {
                for c in 0..4 {
                    row[c] += columns[right][c];
                }
                right += 1;
            }
            let weight = row[3];
            low.push(if weight == 0 { image[y * width + x] } else { std::array::from_fn(|c| ((row[c] + weight / 2) / weight) as u8) });
        }
    }
    low
}

impl Retouch {
    /// Compute the low band once. Changing a gain or mask reuses it at full resolution.
    pub fn separate(width: usize, image: &[[u8; 3]], radius: usize) -> Result<Retouch, Refusal> {
        Self::separate_with_alpha(width, image, None, radius)
    }

    /// Weight the neighbourhood by opacity so hidden RGB cannot colour visible edges.
    /// The caller owns alpha and supplies straight RGB. Coverage remains independent.
    pub fn separate_with_alpha(width: usize, image: &[[u8; 3]], alpha: Option<&[u8]>, radius: usize) -> Result<Retouch, Refusal> {
        use craft_brush_pack::{MAX_MASK_PIXELS, MAX_MASK_SIDE};
        if !(2..=MAX_MASK_SIDE).contains(&width)
            || image.len() > MAX_MASK_PIXELS
            || alpha.is_some_and(|a| a.len() != image.len())
            || !image.len().is_multiple_of(width)
            || !(2..=MAX_MASK_SIDE).contains(&(image.len() / width))
        {
            return Err(Refusal::Layout);
        }
        if !(1..=8).contains(&radius) {
            return Err(Refusal::Radius);
        }
        Ok(Retouch {
            width,
            low: low_band(width, image, alpha, radius),
            original: image.to_vec(),
            mask: vec![0; image.len()],
            detail_gain: 1.0,
            tone_gain: 1.0,
        })
    }

    pub fn set_mask(&mut self, mask: &[u8]) -> Result<(), Refusal> {
        if mask.len() != self.low.len() {
            return Err(Refusal::Mask);
        }
        self.mask.copy_from_slice(mask);
        Ok(())
    }

    pub fn set_gains(&mut self, detail_gain: f32, tone_gain: f32) -> Result<(), Refusal> {
        let ok = |g: f32| g.is_finite() && (0.0..=2.0).contains(&g);
        if !ok(detail_gain) || !ok(tone_gain) {
            return Err(Refusal::Gain);
        }
        self.detail_gain = detail_gain;
        self.tone_gain = tone_gain;
        Ok(())
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn recompose(&self) -> Vec<[u8; 3]> {
        if self.detail_gain == 1.0 && self.tone_gain == 1.0 {
            return self.original.clone();
        }
        self.low
            .iter()
            .zip(&self.original)
            .zip(&self.mask)
            .map(|((low, original), &m)| {
                if m == 0 {
                    return *original;
                }
                let w = f32::from(m) / 255.0;
                let detail = 1.0 + (self.detail_gain - 1.0) * w;
                let tone = 1.0 + (self.tone_gain - 1.0) * w;
                std::array::from_fn(|c| {
                    let mean = f32::from(low[c]);
                    (mean * tone + (f32::from(original[c]) - mean) * detail).round().clamp(0.0, 255.0) as u8
                })
            })
            .collect()
    }
}

fn sample(width: usize, height: usize) -> Vec<[u8; 3]> {
    let mut seed = 0x2545_f491_u32;
    (0..width * height)
        .map(|i| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let (x, y) = ((i % width) as i32, (i / width) as i32);
            let shade = 170 - ((x - 8).pow(2) + (y - 8).pow(2)) / 2;
            let grain = (seed % 25) as i32 - 12;
            let v = |base: i32| (base + shade / 3 + grain).clamp(0, 255) as u8;
            [v(150), v(110), v(95)]
        })
        .collect()
}

fn roughness(width: usize, image: &[[u8; 3]], mask: &[u8]) -> u32 {
    (1..image.len())
        .filter(|&i| i % width != 0 && mask[i] > 0 && mask[i - 1] > 0)
        .map(|i| (0..3).map(|c| u32::from(image[i][c].abs_diff(image[i - 1][c]))).sum::<u32>())
        .sum()
}

pub fn demo() -> String {
    let (w, h) = (16, 16);
    let image = sample(w, h);
    let mask: Vec<u8> = (0..w * h).map(|i| if (4..12).contains(&(i % w)) && (4..12).contains(&(i / w)) { 255 } else { 0 }).collect();
    let run = || -> Result<String, Refusal> {
        let mut edit = Retouch::separate(w, &image, 2)?;
        let identity = edit.recompose() == image;
        edit.set_mask(&mask)?;
        edit.set_gains(0.3, 1.05)?;
        let smoothed = edit.recompose();
        let outside = (0..w * h).filter(|&i| mask[i] == 0).all(|i| smoothed[i] == image[i]);
        edit.set_gains(1.0, 1.0)?;
        let restored = edit.recompose() == image;
        Ok(format!(
            "portrait {w}x{h}: identity {identity}, masked roughness {} -> {}, outside unchanged {outside}, back to identity {restored}",
            roughness(w, &image, &mask),
            roughness(w, &smoothed, &mask)
        ))
    };
    run().unwrap_or_else(|e| format!("portrait refused: {e:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mask(w: usize, h: usize) -> Vec<u8> {
        (0..w * h).map(|i| if i % w >= w / 2 { 255 } else { 0 }).collect()
    }

    #[test]
    fn separation_recomposes_exactly() {
        for radius in [1, 3, 8] {
            let image = sample(20, 12);
            assert_eq!(Retouch::separate(20, &image, radius).unwrap().recompose(), image);
        }
    }

    #[test]
    fn lowered_detail_smooths_only_inside_the_mask() {
        let image = sample(16, 16);
        let m = mask(16, 16);
        let mut edit = Retouch::separate(16, &image, 2).unwrap();
        edit.set_mask(&m).unwrap();
        edit.set_gains(0.2, 1.0).unwrap();
        let out = edit.recompose();
        assert!(roughness(16, &out, &m) < roughness(16, &image, &m));
        assert!((0..out.len()).filter(|&i| m[i] == 0).all(|i| out[i] == image[i]));
    }

    #[test]
    fn edits_stay_reversible() {
        let image = sample(16, 16);
        let mut edit = Retouch::separate(16, &image, 2).unwrap();
        edit.set_mask(&mask(16, 16)).unwrap();
        edit.set_gains(1.8, 0.6).unwrap();
        assert_ne!(edit.recompose(), image);
        edit.set_gains(1.0, 1.0).unwrap();
        assert_eq!(edit.recompose(), image);
    }

    #[test]
    fn hostile_inputs_are_refused() {
        let image = sample(16, 16);
        assert_eq!(Retouch::separate(15, &image, 2), Err(Refusal::Layout));
        assert_eq!(Retouch::separate(1, &image[..4], 2), Err(Refusal::Layout));
        assert_eq!(Retouch::separate(16, &image, 0), Err(Refusal::Radius));
        let mut edit = Retouch::separate(16, &image, 2).unwrap();
        assert_eq!(edit.set_mask(&[0; 3]), Err(Refusal::Mask));
        assert_eq!(edit.set_gains(f32::NAN, 1.0), Err(Refusal::Gain));
        assert_eq!(edit.set_gains(1.0, 3.0), Err(Refusal::Gain));
    }

    #[test]
    fn demo_reports_identity_and_smoothing() {
        let text = demo();
        assert!(text.contains("identity true") && text.contains("back to identity true"), "{text}");
    }
}
