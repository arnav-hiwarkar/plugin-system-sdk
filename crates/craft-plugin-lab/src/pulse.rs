use craft_field::{Appearance, Field, FrameSignals, Node};

pub const MAX_FRAMES: usize = 360;
pub const MAX_SIDE: usize = 192;
const COLUMNS: usize = 8;
const ROWS: usize = 6;
const CELLS: usize = COLUMNS * ROWS;

/// Bounded frame statistics. The decoder can release each frame immediately.
#[derive(Clone, Copy)]
pub struct Reading {
    exposure: f32,
    cells: [f32; CELLS],
    occupied: u64,
    extra: Option<[[f32; 3]; 2]>,
}

impl Reading {
    /// A premultiplied, linear Rec.709 image. Black letterbox transparency has no weight.
    pub fn measure(width: usize, height: usize, rgba: &[f32]) -> Result<Self, &'static str> {
        Self::read::<false>(width, height, rgba)
    }

    /// Collect mean color and tonal occupancy only when the reviewed program requests frame signals.
    pub fn measure_signals(width: usize, height: usize, rgba: &[f32]) -> Result<Self, &'static str> {
        Self::read::<true>(width, height, rgba)
    }

    fn read<const SIGNALS: bool>(width: usize, height: usize, rgba: &[f32]) -> Result<Self, &'static str> {
        if !(COLUMNS..=MAX_SIDE).contains(&width) || !(ROWS..=MAX_SIDE).contains(&height) || rgba.len() != width * height * 4 {
            return Err("Meter one scaled linear image of 8×6 to 192×192 pixels.");
        }
        let rows = rgba.chunks_exact(4 * width).map(|row| row.as_chunks::<4>().0.iter().map(|p| [p[0], p[1], p[2], p[3]]));
        Self::accumulate::<SIGNALS, true>(width, height, rows, || false)
    }

    /// Analyze a straight 8-bit gray, gray-alpha, RGB or RGBA still without a full linear copy.
    /// The caller supplies tightly packed rows in display orientation and an sRGB transfer curve.
    pub fn measure_srgb8_until(
        width: usize,
        height: usize,
        channels: usize,
        bytes: &[u8],
        cancelled: impl Fn() -> bool,
    ) -> Result<Self, &'static str> {
        if !(COLUMNS..=8192).contains(&width)
            || !(ROWS..=8192).contains(&height)
            || width * height > 16 * 1024 * 1024
            || !(1..=4).contains(&channels)
            || bytes.len() != width * height * channels
        {
            return Err("Use contiguous 8-bit gray or RGB samples, at least 8×6 and at most 16 Mi pixels.");
        }
        static LINEAR: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
        let table = LINEAR.get_or_init(|| {
            std::array::from_fn(|i| {
                let c = i as f32 / 255.0;
                if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
            })
        });
        let decode = |p: &[u8]| {
            let a = if channels == 2 || channels == 4 { f32::from(p[channels - 1]) / 255.0 } else { 1.0 };
            let r = table[usize::from(p[0])] * a;
            if channels < 3 { [r, r, r, a] } else { [r, table[usize::from(p[1])] * a, table[usize::from(p[2])] * a, a] }
        };
        let rows = bytes.chunks_exact(channels * width).map(|row| row.chunks_exact(channels).map(decode));
        Self::accumulate::<true, false>(width, height, rows, cancelled)
    }

    fn accumulate<const SIGNALS: bool, const CHECK: bool>(
        width: usize,
        height: usize,
        rows: impl Iterator<Item = impl Iterator<Item = [f32; 4]>>,
        cancelled: impl Fn() -> bool,
    ) -> Result<Self, &'static str> {
        let mut luma = [0.0f64; CELLS];
        let mut weights = [0.0f64; CELLS];
        let mut rgb = [0.0f64; 3];
        for (y, row) in rows.enumerate() {
            if cancelled() {
                return Err("Measurement cancelled.");
            }
            let mut cell = y * ROWS / height * COLUMNS;
            let mut boundary = width;
            for (x, pixel) in row.enumerate() {
                if x * COLUMNS >= boundary {
                    cell += 1;
                    boundary += width;
                }
                if CHECK && (!pixel.iter().all(|v| v.is_finite()) || !(0.0..=1.0).contains(&pixel[3])) {
                    return Err("Cannot meter non-finite color or invalid opacity.");
                }
                let alpha = f64::from(pixel[3]);
                if alpha < 0.05 {
                    continue;
                }
                let y = 0.2126 * f64::from(pixel[0]) + 0.7152 * f64::from(pixel[1]) + 0.0722 * f64::from(pixel[2]);
                luma[cell] += y.clamp(0.0, alpha);
                weights[cell] += alpha;
                if SIGNALS {
                    for c in 0..3 {
                        rgb[c] += f64::from(pixel[c]).clamp(0.0, alpha);
                    }
                }
            }
        }
        let mut cells = [0.0; CELLS];
        let mut occupied = 0u64;
        let mut sum = 0.0;
        let (mut dark, mut bright) = (0u32, 0u32);
        let (mut lo, mut hi) = (0.0_f32, -12.0_f32);
        for (i, (&total, &weight)) in luma.iter().zip(&weights).enumerate() {
            if weight > 0.0 {
                let level = total / weight;
                let log = level.max(1.0 / 4096.0).log2() as f32;
                if SIGNALS {
                    dark += u32::from(level <= 0.08);
                    bright += u32::from(level >= 0.80);
                    lo = lo.min(log);
                    hi = hi.max(log);
                }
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
        let extra = SIGNALS.then(|| {
            let weight: f64 = weights.iter().sum();
            let mean = rgb.map(|v| (v / weight).clamp(0.0, 1.0) as f32);
            let n = occupied.count_ones() as f32;
            [mean, [dark as f32 / n, bright as f32 / n, (hi - lo) / 12.0]]
        });
        Ok(Self { exposure, cells, occupied, extra })
    }

    /// Mean log luminance in stops, before the proposed correction.
    pub fn exposure(&self) -> f32 {
        self.exposure
    }

    fn separated(&self, other: &Self, threshold: f32) -> bool {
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

/// Editable grading channels in native units. Saturation is a percentage, exposure is in stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Exposure,
    Temperature,
    Tint,
    Saturation,
    Contrast,
    Highlights,
    Shadows,
}

impl Channel {
    const COLOR: [Self; 6] = [Self::Temperature, Self::Tint, Self::Saturation, Self::Contrast, Self::Highlights, Self::Shadows];

    pub fn neutral(self) -> f32 {
        if self == Self::Saturation { 100.0 } else { 0.0 }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Exposure => "Exposure",
            Self::Temperature => "Temperature",
            Self::Tint => "Tint",
            Self::Saturation => "Saturation",
            Self::Contrast => "Contrast",
            Self::Highlights => "Highlights",
            Self::Shadows => "Shadows",
        }
    }
}

pub struct Curve {
    pub stops: Vec<f32>,
    pub boundaries: Vec<usize>,
    color: Vec<f32>,
    signals: Vec<FrameSignals>,
}

impl Curve {
    /// Measurements behind one proposed edit. Ordinary brightness-only programs retain none.
    pub fn signals(&self, frame: usize) -> Option<FrameSignals> {
        self.signals.get(frame).copied()
    }

    /// Show the measured inputs behind the selected frame on an author or editor graph.
    pub fn meter_summary(&self, frame: usize) -> Option<String> {
        let FrameSignals { rgb: [r, g, b], tones: [dark, bright, range], shot: [progress, first, last] } = self.signals(frame)?;
        let edge = match (first == 1.0, last == 1.0) {
            (true, true) => " · single frame",
            (true, false) => " · first",
            (false, true) => " · last",
            _ => "",
        };
        Some(format!(
            "Mean RGB {r:.3} {g:.3} {b:.3}\nDark {:.0}% · bright {:.0}% · range {:.2} EV\nShot {:.1}%{edge}",
            dark * 100.0,
            bright * 100.0,
            range * 12.0,
            progress * 100.0
        ))
    }

    /// Exposure first, followed by the six optional tracks. Each slice covers every frame.
    pub fn tracks(&self) -> impl Iterator<Item = (Channel, &[f32])> {
        std::iter::once((Channel::Exposure, self.stops.as_slice()))
            .chain(Channel::COLOR.into_iter().zip(self.color.chunks_exact(self.stops.len().max(1))))
    }

    pub fn has_changes(&self) -> bool {
        self.tracks().any(|(channel, values)| values.iter().any(|v| (v - channel.neutral()).abs() >= 0.0001))
    }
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
            if pair[0].separated(&pair[1], self.cut) {
                boundaries.push(i + 1);
            }
        }
        let mut stops = vec![0.0; readings.len()];
        let measured = field.is_some_and(Field::uses_meter);
        let mut signals = Vec::with_capacity(if measured { readings.len() } else { 0 });
        let mut start = 0;
        for end in boundaries.iter().copied().chain([readings.len()]) {
            for i in start..end {
                if measured {
                    let [rgb, tones] = readings[i].extra.ok_or("This program needs mean color and tonal measurements. Meter the clip again.")?;
                    let t = if end - start == 1 { 0.5 } else { (i - start) as f32 / (end - start - 1) as f32 };
                    let shot = [t, f32::from(u8::from(i == start)), f32::from(u8::from(i + 1 == end))];
                    signals.push(FrameSignals { rgb, tones, shot });
                }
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
        let mut color = Vec::new();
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
            if field.has_outputs() {
                let mut extra = vec![Appearance { tint: [0.5; 3], shape: [0.5; 3] }; input.len()];
                if measured {
                    field.metered(&mut input, &signals, Some(&mut extra))?;
                } else {
                    field.series(&mut input, &mut extra)?;
                }
                color.reserve_exact(Channel::COLOR.len() * input.len());
                for (c, channel) in Channel::COLOR.into_iter().enumerate() {
                    let base = channel.neutral();
                    for (primary, sample) in input.iter().zip(&extra) {
                        let v = if c < 3 { sample.tint[c] } else { sample.shape[c - 3] };
                        let delta = if primary[2] < 0.5 { 0.0 } else { (v - 0.5) * 200.0 * self.strength };
                        color.push(base + delta);
                    }
                }
            } else if measured {
                field.metered(&mut input, &signals, None)?;
            } else {
                field.prepare(input.len(), 1)?.row(0, &mut input)?;
            }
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
        Ok(Curve { stops, boundaries, color, signals })
    }
}
