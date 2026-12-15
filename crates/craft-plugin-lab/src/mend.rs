#[cfg(feature = "lab")]
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    Layout,
    TooMuchDamage,
    NoDonor(usize),
}

#[cfg(feature = "lab")]
pub fn repair(width: usize, scan: &[[u8; 3]], damage: &[bool], selection: &[bool]) -> Result<Vec<[u8; 3]>, Refusal> {
    if !(3..=1024).contains(&width)
        || !scan.len().is_multiple_of(width)
        || !(3..=1024).contains(&(scan.len() / width))
        || scan.len() != damage.len()
        || scan.len() != selection.len()
    {
        return Err(Refusal::Layout);
    }
    let targets = || (0..scan.len()).filter(|&i| damage[i] && selection[i]);
    if targets().take(4097).count() > 4096 {
        return Err(Refusal::TooMuchDamage);
    }
    let height = scan.len() / width;
    let mut out = scan.to_vec();
    for i in targets() {
        let (x, y) = (i % width, i / width);
        let mut context = Vec::with_capacity(8);
        for row in y.saturating_sub(1)..=(y + 1).min(height - 1) {
            for col in x.saturating_sub(1)..=(x + 1).min(width - 1) {
                let j = row * width + col;
                if !damage[j] {
                    context.push(j);
                }
            }
        }
        if context.len() < 3 {
            return Err(Refusal::NoDonor(i));
        }
        let mut best = None;
        for row in y.saturating_sub(8).max(1)..=(y + 8).min(height - 2) {
            for col in x.saturating_sub(8).max(1)..=(x + 8).min(width - 2) {
                let donor = row * width + col;
                if (donor - width..=donor + width).step_by(width).any(|j| damage[j - 1..=j + 1].contains(&true)) {
                    continue;
                }
                let mut error = 0u32;
                for &j in &context {
                    let p = scan[donor + j - i];
                    for (a, b) in p.into_iter().zip(scan[j]) {
                        error += u32::from(a.abs_diff(b)).pow(2);
                    }
                }
                let score = (error, x.abs_diff(col).pow(2) + y.abs_diff(row).pow(2), donor);
                best = Some(best.map_or(score, |old| score.min(old)));
            }
        }
        let (_, _, donor) = best.ok_or(Refusal::NoDonor(i))?;
        out[i] = scan[donor];
    }
    Ok(out)
}

use craft_brush_pack::{MAX_MASK_PIXELS, MAX_MASK_SIDE, Mask};
use craft_field::{Field, Node};

const MAX_PATCH: usize = 262_144;
const PROBES: usize = 32 * 1024 * 1024;
const BLOCK: usize = 64;

pub struct Mend {
    pub reach: usize,
    pub texture: f32,
    pub strength: f32,
    pub field: Option<Field>,
}

#[derive(Clone, Copy)]
pub struct Sample {
    pub x: u16,
    pub y: u16,
    pub rgba: [u8; 4],
}

/// Straight RGBA samples in row order. Coordinates are local to the reviewed selection bounds.
pub struct Patch {
    pub samples: Vec<Sample>,
    pub size: [usize; 2],
    pub thumbnail: Vec<u8>,
}

struct Scan<'a> {
    width: usize,
    height: usize,
    source: &'a [[u8; 4]],
    mask: &'a [u8],
    paint: &'a [u8],
    probes: usize,
}

impl Scan<'_> {
    fn donor(&mut self, x: usize, y: usize, dx: isize, dy: isize, reach: usize) -> Result<Option<([u8; 3], usize)>, &'static str> {
        for step in 1..=reach {
            let col = x.wrapping_add_signed(dx * step as isize);
            let row = y.wrapping_add_signed(dy * step as isize);
            if col >= self.width || row >= self.height {
                break;
            }
            self.probes = self.probes.checked_sub(1).ok_or("Repair search limit reached. Paint a smaller area.")?;
            let i = row * self.width + col;
            if self.mask[i] == 0 || self.source[i][3] != 255 {
                break;
            }
            if self.paint[i] == 0 {
                let [r, g, b, _] = self.source[i];
                return Ok(Some(([r, g, b], step)));
            }
        }
        Ok(None)
    }

    /// Prefer opposing donors along a continuous edge. Fall back to the two nearest
    /// independent directions at corners. Never feed repaired pixels back into search.
    fn estimate(&mut self, x: usize, y: usize, settings: &Mend) -> Result<[u8; 3], &'static str> {
        let mut closest = [([0u8; 3], usize::MAX); 2];
        let mut score = usize::MAX;
        let mut pair = closest;
        for (dx, dy) in [(1, 0), (0, 1), (1, 1), (1, -1)] {
            let left = self.donor(x, y, dx, dy, settings.reach)?;
            let right = self.donor(x, y, -dx, -dy, settings.reach)?;
            for donor in [left, right].into_iter().flatten() {
                if donor.1 < closest[1].1 {
                    closest[1] = donor;
                    if closest[1].1 < closest[0].1 {
                        closest.swap(0, 1);
                    }
                }
            }
            if let (Some(a), Some(b)) = (left, right) {
                let difference = a.0.into_iter().zip(b.0).map(|(l, r)| usize::from(l.abs_diff(r))).sum::<usize>();
                let cost = difference + (a.1 + b.1) * 2;
                if cost < score {
                    score = cost;
                    pair = [a, b];
                }
            }
        }
        if closest[1].1 == usize::MAX {
            return Err("No clean donors in two directions. Select more surrounding pixels, increase reach or narrow the stroke.");
        }
        let [(a, da), (b, db)] = if score == usize::MAX { closest } else { pair };
        let near = if da <= db { a } else { b };
        Ok(std::array::from_fn(|c| {
            let base = (usize::from(a[c]) * db + usize::from(b[c]) * da) as f32 / (da + db) as f32;
            (base + (f32::from(near[c]) - base) * settings.texture).round() as u8
        }))
    }
}

impl Mend {
    pub fn admit(&self, width: usize, height: usize) -> Result<(), &'static str> {
        if !(2..=MAX_MASK_SIDE).contains(&width) || !(2..=MAX_MASK_SIDE).contains(&height) || width * height > MAX_MASK_PIXELS {
            return Err("Select a smaller donor area with at least two pixels per side.");
        }
        if !(1..=128).contains(&self.reach) || ![self.texture, self.strength].into_iter().all(|v| (0.0..=1.0).contains(&v)) {
            return Err("Use reach 1–128 and texture and strength from zero to one.");
        }
        if let Some(field) = &self.field {
            if field.nodes.contains(&Node::Position) {
                return Err("Mend fields receive donor RGB only.");
            }
            field.admit(BLOCK, MAX_PATCH / BLOCK)?;
        }
        Ok(())
    }

    pub fn render(
        &self,
        width: usize,
        source: &[[u8; 4]],
        selection: &[u8],
        paint: Option<&Mask>,
        cancelled: impl Fn() -> bool,
    ) -> Result<Patch, &'static str> {
        if width == 0
            || !source.len().is_multiple_of(width)
            || source.len() != selection.len()
            || paint.is_some_and(|m| m.width() != width || m.data().len() != source.len())
        {
            return Err("Repair source, selection and brush must share one extent.");
        }
        let height = source.len() / width;
        self.admit(width, height)?;
        let step = width.max(height).div_ceil(384);
        let size = [width.div_ceil(step), height.div_ceil(step)];
        let mut thumbnail = Vec::with_capacity(size[0] * size[1] * 4);
        for y in (0..height).step_by(step) {
            if cancelled() {
                return Err("Preview cancelled.");
            }
            for x in (0..width).step_by(step) {
                let i = y * width + x;
                thumbnail.extend_from_slice(if selection[i] == 0 { &[0; 4] } else { &source[i] });
            }
        }
        let mut samples = Vec::new();
        let Some(paint) = paint else {
            return Ok(Patch { samples, size, thumbnail });
        };
        let mut scan = Scan { width, height, source, mask: selection, paint: paint.data(), probes: PROBES };
        for (y, row) in paint.data().chunks_exact(width).enumerate() {
            if cancelled() {
                return Err("Preview cancelled.");
            }
            let Some(span) = paint.painted_span(y) else { continue };
            for x in span {
                let coverage = row[x];
                if coverage == 0 {
                    continue;
                }
                let i = y * width + x;
                let alpha = (f32::from(coverage) * f32::from(selection[i]) * self.strength / 255.0).round() as u8;
                if alpha == 0 {
                    continue;
                }
                if source[i][3] != 255 {
                    return Err("Mend requires opaque pixels under the stroke.");
                }
                if samples.len() == MAX_PATCH {
                    return Err("Repair up to 262144 painted pixels at a time.");
                }
                if samples.len().is_multiple_of(128) && cancelled() {
                    return Err("Preview cancelled.");
                }
                let [r, g, b] = scan.estimate(x, y, self)?;
                samples.try_reserve(1).map_err(|_| "Not enough memory for the repair layer.")?;
                samples.push(Sample { x: x as u16, y: y as u16, rgba: [r, g, b, alpha] });
            }
        }
        if samples.is_empty() {
            return Err("Paint a mark inside the selection with nonzero strength.");
        }
        let mut kernel = self.field.as_ref().map(|field| field.prepare(BLOCK, samples.len().div_ceil(BLOCK))).transpose()?;
        for (index, chunk) in samples.chunks_mut(BLOCK).enumerate() {
            if cancelled() {
                return Err("Preview cancelled.");
            }
            if let Some(k) = &mut kernel {
                let mut colors = [[0.0; 3]; BLOCK];
                for (sample, color) in chunk.iter().zip(&mut colors) {
                    *color = std::array::from_fn(|c| f32::from(sample.rgba[c]) / 255.0);
                }
                k.row(index, &mut colors)?;
                for (sample, color) in chunk.iter_mut().zip(colors) {
                    sample.rgba[..3].copy_from_slice(&color.map(|v| (v * 255.0).round() as u8));
                }
            }
            for sample in chunk {
                let (x, y) = (usize::from(sample.x), usize::from(sample.y));
                if x.is_multiple_of(step) && y.is_multiple_of(step) {
                    let offset = 4 * ((y / step) * size[0] + x / step);
                    let a = u16::from(sample.rgba[3]);
                    for (dst, &v) in thumbnail[offset..offset + 3].iter_mut().zip(&sample.rgba) {
                        *dst = ((u16::from(*dst) * (255 - a) + u16::from(v) * a + 127) / 255) as u8;
                    }
                }
            }
        }
        Ok(Patch { samples, size, thumbnail })
    }
}
