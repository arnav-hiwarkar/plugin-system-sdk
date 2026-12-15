use craft_field::{Field, Node};

pub const MAX_FRAMES: usize = 360;
pub const MAX_SIDE: usize = 192;
const COLUMNS: usize = 8;
const ROWS: usize = 6;
const CELLS: usize = COLUMNS * ROWS;

/// Log luminance and scene structure only. The decoder can release each frame immediately.
#[derive(Clone, Copy)]
pub struct Reading {
    exposure: f32,
    cells: [f32; CELLS],
    occupied: u64,
}

impl Reading {
    /// A premultiplied, linear Rec.709 image. Black letterbox transparency has no weight.
    pub fn measure(width: usize, height: usize, rgba: &[f32]) -> Result<Self, &'static str> {
        if !(COLUMNS..=MAX_SIDE).contains(&width) || !(ROWS..=MAX_SIDE).contains(&height) || rgba.len() != width * height * 4 {
            return Err("Meter one scaled linear image of 8×6 to 192×192 pixels.");
        }
        let mut luma = [0.0f64; CELLS];
        let mut weights = [0.0f64; CELLS];
        for (y, row) in rgba.chunks_exact(4 * width).enumerate() {
            let start = y * ROWS / height * COLUMNS;
            for (x, pixel) in row.chunks_exact(4).enumerate() {
                if !pixel.iter().all(|v| v.is_finite()) || !(0.0..=1.0).contains(&pixel[3]) {
                    return Err("Cannot meter non-finite color or invalid opacity.");
                }
                let alpha = f64::from(pixel[3]);
                if alpha < 0.05 {
                    continue;
                }
                let cell = start + x * COLUMNS / width;
                let y = 0.2126 * f64::from(pixel[0]) + 0.7152 * f64::from(pixel[1]) + 0.0722 * f64::from(pixel[2]);
                luma[cell] += y.clamp(0.0, alpha);
                weights[cell] += alpha;
            }
        }
        let mut cells = [0.0; CELLS];
        let mut occupied = 0u64;
        let mut sum = 0.0;
        for (i, (&total, &weight)) in luma.iter().zip(&weights).enumerate() {
            if weight > 0.0 {
                let log = (total / weight).max(1.0 / 4096.0).log2() as f32;
                cells[i] = log;
                sum += log;
                occupied |= 1 << i;
            }
        }
        if occupied == 0 {
            return Err("The clip contains a fully transparent frame.");
        }
        let exposure = sum / occupied.count_ones() as f32;
        for v in &mut cells {
            *v -= exposure;
        }
        Ok(Self { exposure, cells, occupied })
    }

    fn separated(self, other: Self, threshold: f32) -> bool {
        let common = self.occupied & other.occupied;
        let union = self.occupied | other.occupied;
        if common.count_ones() * 4 < union.count_ones() * 3 || (self.exposure - other.exposure).abs() > 1.5 {
            return true;
        }
        let mut difference = 0.0;
        for (i, (&a, &b)) in self.cells.iter().zip(&other.cells).enumerate() {
            if common & (1 << i) != 0 {
                difference += (a - b).abs();
            }
        }
        difference > threshold * common.count_ones() as f32
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Pulse {
    pub radius: usize,
    pub max_stops: f32,
    pub cut: f32,
    pub strength: f32,
}

pub struct Curve {
    pub stops: Vec<f32>,
    pub boundaries: Vec<usize>,
}

impl Pulse {
    /// Fit a local linear trend within each shot. Preserve a steady fade even at the ends.
    pub fn correct(&self, readings: &[Reading], field: Option<&Field>) -> Result<Curve, &'static str> {
        if !(3..=MAX_FRAMES).contains(&readings.len()) {
            return Err("Select a clip of 3–360 whole frames.");
        }
        if !(1..=12).contains(&self.radius)
            || !(0.01..=1.5).contains(&self.max_stops)
            || !(0.05..=2.0).contains(&self.cut)
            || !(0.0..=1.0).contains(&self.strength)
        {
            return Err("Use radius 1–12, limit 0.01–1.5 stops, cut threshold 0.05–2 and strength 0–1.");
        }
        let mut boundaries = Vec::new();
        for (i, pair) in readings.windows(2).enumerate() {
            if pair[0].separated(pair[1], self.cut) {
                boundaries.push(i + 1);
            }
        }
        let mut stops = vec![0.0; readings.len()];
        let mut start = 0;
        for end in boundaries.iter().copied().chain([readings.len()]) {
            for i in start..end {
                let first = i.saturating_sub(self.radius).max(start);
                let last = (i + self.radius + 1).min(end);
                if last - first < 3 || readings[i].exposure <= -11.0 {
                    continue;
                }
                let (mut x, mut xx, mut y, mut xy) = (0.0, 0.0, 0.0, 0.0);
                for (offset, r) in readings[first..last].iter().enumerate() {
                    let t = (first + offset) as f64 - i as f64;
                    x += t;
                    xx += t * t;
                    y += f64::from(r.exposure);
                    xy += t * f64::from(r.exposure);
                }
                let fit = (y * xx - x * xy) / ((last - first) as f64 * xx - x * x);
                let delta = (fit - f64::from(readings[i].exposure)) as f32;
                if delta.abs() >= 0.002 {
                    stops[i] = delta.clamp(-self.max_stops, self.max_stops);
                }
            }
            start = end;
        }
        if let Some(field) = field {
            if field.nodes.contains(&Node::Position) {
                return Err("Pulse takes brightness, correction size and time.");
            }
            let mut input: Vec<_> = stops
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    [readings[i].exposure.exp2().clamp(0.0, 1.0), (v.abs() / self.max_stops).min(1.0), i as f32 / (readings.len() - 1) as f32]
                })
                .collect();
            field.prepare(input.len(), 1)?.row(0, &mut input)?;
            for (delta, [lift, lower, gate]) in stops.iter_mut().zip(input) {
                *delta *= if gate < 0.5 {
                    0.0
                } else if *delta > 0.0 {
                    lift
                } else {
                    lower
                };
            }
        }
        for v in &mut stops {
            *v *= self.strength;
        }
        Ok(Curve { stops, boundaries })
    }
}
