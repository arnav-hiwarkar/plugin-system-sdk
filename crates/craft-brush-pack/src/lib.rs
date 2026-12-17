//! Data-only brush packs: a versioned JSON file of procedural round brushes that any app can load,
//! check against the capabilities it offers, and paint into an 8-bit mask as ordered dabs.

pub mod holdout;
pub mod strokes;
use serde::{Deserialize, Serialize};

/// The only pack format this crate reads.
pub const FORMAT: u32 = 1;
/// Largest pack file accepted, in bytes.
pub const MAX_PACK_BYTES: usize = 16 * 1024;
/// Most brushes in one pack.
pub const MAX_BRUSHES: usize = 16;
/// Most points in one stroke.
pub const MAX_POINTS: usize = 256;
/// Most dabs one stroke may produce.
pub const MAX_DABS: usize = 4096;
/// Largest mask side, in pixels.
pub const MAX_MASK_SIDE: usize = 8192;
/// Maximum coverage storage, in single-byte pixels.
pub const MAX_MASK_PIXELS: usize = 24 * 1024 * 1024;
/// Capabilities a pack may name in `requires`.
pub const KNOWN_CAPABILITIES: [&str; 2] = ["mask.paint", "input.pressure"];

/// Why a pack, mask or stroke was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    TooLarge,
    Malformed(String),
    Format(u32),
    Bounds(&'static str),
    DuplicateBrush(String),
    UnknownCapability(String),
    UnsupportedCapability(String),
    UndeclaredPressure(String),
    NoSuchBrush(String),
    Stroke(&'static str),
    TooManyDabs,
}

/// Portable JSON source, validated as a whole when bound to host capabilities.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackFile {
    format: u32,
    pub name: String,
    requires: Vec<String>,
    pub brushes: Vec<BrushSpec>,
}

/// One procedural round brush. Pressure scales size and flow towards zero by the given amounts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BrushSpec {
    pub name: String,
    pub radius: f32,
    pub hardness: f32,
    pub spacing: f32,
    pub flow: f32,
    pub pressure_size: f32,
    pub pressure_flow: f32,
}

impl BrushSpec {
    pub fn round(name: impl Into<String>, radius: f32) -> Self {
        Self { name: name.into(), radius, hardness: 0.8, spacing: 0.15, flow: 1.0, pressure_size: 0.0, pressure_flow: 0.0 }
    }
}

/// A preset checked against the host's current brush capabilities.
#[derive(Debug, Clone, PartialEq)]
pub struct Brush(BrushSpec);

/// A validated pack.
#[derive(Debug, Clone, PartialEq)]
pub struct Pack {
    pub name: String,
    requires: Vec<String>,
    brushes: Vec<Brush>,
}

/// One input sample: position in mask pixels and pressure in `0..=1`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StrokePoint {
    pub x: f32,
    pub y: f32,
    pub pressure: f32,
}

/// One stamp of a brush, in stroke order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dab {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub flow: f32,
}

/// An 8-bit coverage mask, row-major.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mask {
    width: usize,
    height: usize,
    data: Vec<u8>,
    rows: Vec<[u16; 2]>,
}

fn in_range(v: f32, lo: f32, hi: f32) -> bool {
    v.is_finite() && (lo..=hi).contains(&v)
}

fn name_ok(name: &str) -> bool {
    (1..=48).contains(&name.chars().count()) && !name.chars().any(char::is_control)
}

impl PackFile {
    pub fn new(name: impl Into<String>, brushes: Vec<BrushSpec>) -> Result<Self, Refusal> {
        let mut file = Self { format: FORMAT, name: name.into(), requires: vec!["mask.paint".into()], brushes };
        file.update_pressure();
        file.bind(&KNOWN_CAPABILITIES)?;
        Ok(file)
    }

    /// Append a validated pack in preset order. Preserve both capability declarations and the original default.
    pub fn combined(&self, extra: &Self) -> Result<Self, Refusal> {
        self.bind(&KNOWN_CAPABILITIES)?;
        extra.bind(&KNOWN_CAPABILITIES)?;
        let mut result = self.clone();
        for cap in &extra.requires {
            if !result.requires.contains(cap) {
                result.requires.push(cap.clone());
            }
        }
        result.brushes.extend_from_slice(&extra.brushes);
        result.bind(&KNOWN_CAPABILITIES)?;
        Ok(result)
    }

    /// Bake the original size and flow at one constant pressure into a separate mouse-compatible pack.
    pub fn fixed_pressure(&self, pressure: f32) -> Result<Self, Refusal> {
        if !in_range(pressure, 0.0, 1.0) {
            return Err(Refusal::Bounds("pressure"));
        }
        let pack = self.bind(&KNOWN_CAPABILITIES)?;
        let brushes = pack
            .brushes
            .into_iter()
            .map(|brush| {
                let dab = brush.dab_at(0.0, 0.0, pressure);
                BrushSpec { radius: dab.radius, flow: dab.flow, pressure_size: 0.0, pressure_flow: 0.0, ..brush.0 }
            })
            .collect();
        Self::new(pack.name, brushes)
    }

    /// Refresh the pressure declaration after editing a preset. Import never changes requirements.
    pub fn update_pressure(&mut self) {
        let needed = self.brushes.iter().any(|b| b.pressure_size > 0.0 || b.pressure_flow > 0.0);
        if needed && !self.uses_pressure() {
            self.requires.push("input.pressure".into());
        } else if !needed {
            self.requires.retain(|c| c != "input.pressure");
        }
    }

    pub fn read(bytes: &[u8]) -> Result<Self, Refusal> {
        if bytes.len() > MAX_PACK_BYTES {
            return Err(Refusal::TooLarge);
        }
        let file: Self = serde_json::from_slice(bytes).map_err(|e| Refusal::Malformed(e.to_string()))?;
        file.bind(&KNOWN_CAPABILITIES)?;
        Ok(file)
    }

    pub fn source(&self) -> Result<Vec<u8>, Refusal> {
        self.bind(&KNOWN_CAPABILITIES)?;
        let pretty = serde_json::to_vec_pretty(self).map_err(|e| Refusal::Malformed(e.to_string()))?;
        if pretty.len() <= MAX_PACK_BYTES { Ok(pretty) } else { serde_json::to_vec(self).map_err(|e| Refusal::Malformed(e.to_string())) }
    }

    /// Embedded packs share the same size and capability rules as standalone packs.
    pub fn bind(&self, host: &[&str]) -> Result<Pack, Refusal> {
        if serde_json::to_vec(self).map_err(|e| Refusal::Malformed(e.to_string()))?.len() > MAX_PACK_BYTES {
            return Err(Refusal::TooLarge);
        }
        Pack::from_file(self.clone(), host)
    }

    pub fn uses_pressure(&self) -> bool {
        self.requires.iter().any(|c| c == "input.pressure")
    }
}

impl Pack {
    /// Parses and validates a pack, refusing any capability the host does not offer.
    pub fn load(json: &str, host: &[&str]) -> Result<Pack, Refusal> {
        if json.len() > MAX_PACK_BYTES {
            return Err(Refusal::TooLarge);
        }
        let file: PackFile = serde_json::from_str(json).map_err(|e| Refusal::Malformed(e.to_string()))?;
        Self::from_file(file, host)
    }

    fn from_file(file: PackFile, host: &[&str]) -> Result<Pack, Refusal> {
        if file.format != FORMAT {
            return Err(Refusal::Format(file.format));
        }
        if !name_ok(&file.name) {
            return Err(Refusal::Bounds("pack name"));
        }
        for cap in &file.requires {
            if !KNOWN_CAPABILITIES.contains(&cap.as_str()) {
                return Err(Refusal::UnknownCapability(cap.clone()));
            }
            if !host.contains(&cap.as_str()) {
                return Err(Refusal::UnsupportedCapability(cap.clone()));
            }
        }
        if !file.requires.iter().any(|c| c == "mask.paint") {
            return Err(Refusal::Bounds("requires mask.paint"));
        }
        if !(1..=MAX_BRUSHES).contains(&file.brushes.len()) {
            return Err(Refusal::Bounds("brush count"));
        }
        let pressure = file.requires.iter().any(|c| c == "input.pressure");
        for (i, b) in file.brushes.iter().enumerate() {
            if !name_ok(&b.name) {
                return Err(Refusal::Bounds("brush name"));
            }
            if file.brushes[..i].iter().any(|o| o.name == b.name) {
                return Err(Refusal::DuplicateBrush(b.name.clone()));
            }
            if !in_range(b.radius, 0.5, 64.0) {
                return Err(Refusal::Bounds("radius"));
            }
            if !in_range(b.hardness, 0.0, 1.0) || !in_range(b.flow, 0.0, 1.0) {
                return Err(Refusal::Bounds("hardness or flow"));
            }
            if !in_range(b.spacing, 0.05, 2.0) {
                return Err(Refusal::Bounds("spacing"));
            }
            if !in_range(b.pressure_size, 0.0, 1.0) || !in_range(b.pressure_flow, 0.0, 1.0) {
                return Err(Refusal::Bounds("pressure"));
            }
            if !pressure && (b.pressure_size > 0.0 || b.pressure_flow > 0.0) {
                return Err(Refusal::UndeclaredPressure(b.name.clone()));
            }
        }
        Ok(Pack { name: file.name, requires: file.requires, brushes: file.brushes.into_iter().map(Brush).collect() })
    }

    /// Validated presets in author order.
    pub fn brushes(&self) -> &[Brush] {
        &self.brushes
    }

    /// Capabilities required by the whole pack.
    pub fn requires(&self) -> &[String] {
        &self.requires
    }

    /// Finds a brush by name.
    pub fn brush(&self, name: &str) -> Result<&Brush, Refusal> {
        self.brushes.iter().find(|b| b.name() == name).ok_or_else(|| Refusal::NoSuchBrush(name.to_owned()))
    }
}

impl Brush {
    /// The preset name, unique within its pack.
    pub fn name(&self) -> &str {
        &self.0.name
    }

    fn dab_at(&self, x: f32, y: f32, pressure: f32) -> Dab {
        let lack = 1.0 - pressure;
        Dab { x, y, radius: (self.0.radius * (1.0 - self.0.pressure_size * lack)).max(0.5), flow: self.0.flow * (1.0 - self.0.pressure_flow * lack) }
    }

    /// Places dabs along a stroke in order, spaced by `spacing` times the current radius.
    pub fn dabs(&self, stroke: &[StrokePoint]) -> Result<Vec<Dab>, Refusal> {
        let mut out = Vec::new();
        self.fill_dabs(stroke, &mut out)?;
        Ok(out)
    }

    fn fill_dabs(&self, stroke: &[StrokePoint], out: &mut Vec<Dab>) -> Result<(), Refusal> {
        out.clear();
        if !(1..=MAX_POINTS).contains(&stroke.len()) {
            return Err(Refusal::Stroke("point count"));
        }
        let limit = MAX_MASK_SIDE as f32 * 2.0;
        if stroke.iter().any(|p| !in_range(p.x, -limit, limit) || !in_range(p.y, -limit, limit)) {
            return Err(Refusal::Stroke("position"));
        }
        if stroke.iter().any(|p| !in_range(p.pressure, 0.0, 1.0)) {
            return Err(Refusal::Stroke("pressure"));
        }
        let first = stroke[0];
        out.push(self.dab_at(first.x, first.y, first.pressure));
        let mut next = self.step(&out[0]);
        for pair in stroke.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let length = (b.x - a.x).hypot(b.y - a.y);
            if length <= 0.0 {
                continue;
            }
            while next <= length {
                let t = next / length;
                let dab = self.dab_at(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, a.pressure + (b.pressure - a.pressure) * t);
                if out.len() == MAX_DABS {
                    return Err(Refusal::TooManyDabs);
                }
                next += self.step(&dab);
                out.push(dab);
            }
            next -= length;
        }
        Ok(())
    }

    fn step(&self, dab: &Dab) -> f32 {
        (self.0.spacing * dab.radius).max(0.25)
    }

    /// Paint into a new private mask. Bound total work across all strokes, including stamps outside the mask.
    pub fn coverage(&self, width: usize, height: usize, strokes: &[Vec<StrokePoint>], origin: [f32; 2]) -> Result<Mask, Refusal> {
        self.coverage_until(width, height, strokes, origin, || false)
    }

    /// Check cancellation before allocation and between dabs. Never return partial coverage.
    pub fn coverage_until(
        &self,
        width: usize,
        height: usize,
        strokes: &[Vec<StrokePoint>],
        origin: [f32; 2],
        cancelled: impl Fn() -> bool,
    ) -> Result<Mask, Refusal> {
        if cancelled() {
            return Err(Refusal::Stroke("cancelled"));
        }
        if strokes.is_empty() || strokes.len() > 64 {
            return Err(Refusal::Stroke("stroke count"));
        }
        let mut mask = Mask::new(width, height)?;
        let mut remaining = 32_usize * 1024 * 1024;
        let mut local = Vec::with_capacity(MAX_POINTS);
        let mut dabs = Vec::new();
        for stroke in strokes {
            if stroke.len() > MAX_POINTS {
                return Err(Refusal::Stroke("point count"));
            }
            local.clear();
            local.extend(stroke.iter().map(|p| StrokePoint { x: p.x - origin[0], y: p.y - origin[1], pressure: p.pressure }));
            self.fill_dabs(&local, &mut dabs)?;
            for &dab in &dabs {
                if cancelled() {
                    return Err(Refusal::Stroke("cancelled"));
                }
                let side = 2 * dab.radius.ceil() as usize + 1;
                remaining = remaining.checked_sub(side * side).ok_or(Refusal::Stroke("brush area budget exceeded"))?;
                mask.stamp(&dab, self.0.hardness);
            }
        }
        Ok(mask)
    }

    /// Paints a stroke into the mask and returns how many dabs were stamped.
    pub fn paint(&self, mask: &mut Mask, stroke: &[StrokePoint]) -> Result<usize, Refusal> {
        let dabs = self.dabs(stroke)?;
        for dab in &dabs {
            mask.stamp(dab, self.0.hardness);
        }
        Ok(dabs.len())
    }
}

impl Mask {
    /// A clear mask; each side must be `1..=MAX_MASK_SIDE`.
    pub fn new(width: usize, height: usize) -> Result<Mask, Refusal> {
        if !(1..=MAX_MASK_SIDE).contains(&width) || !(1..=MAX_MASK_SIDE).contains(&height) || width * height > MAX_MASK_PIXELS {
            return Err(Refusal::Bounds("mask size"));
        }
        let mut data = Vec::new();
        data.try_reserve_exact(width * height).map_err(|_| Refusal::Bounds("not enough memory for mask"))?;
        data.resize(width * height, 0);
        Ok(Mask { width, height, data, rows: vec![[u16::MAX, 0]; height] })
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// First through last nonzero pixel, with an exclusive end. Gaps retain their original coverage.
    pub fn painted_span(&self, y: usize) -> Option<std::ops::Range<usize>> {
        let &[start, end] = self.rows.get(y)?;
        (start < end).then(|| usize::from(start)..usize::from(end))
    }

    fn stamp(&mut self, dab: &Dab, hardness: f32) {
        let x0 = (dab.x - dab.radius).floor().max(0.0) as usize;
        let y0 = (dab.y - dab.radius).floor().max(0.0) as usize;
        let x1 = ((dab.x + dab.radius).ceil().max(0.0) as usize).min(self.width);
        let y1 = ((dab.y + dab.radius).ceil().max(0.0) as usize).min(self.height);
        if x0 >= x1 || y0 >= y1 || dab.flow == 0.0 {
            return;
        }
        for y in y0..y1 {
            let dy = y as f32 + 0.5 - dab.y;
            let row = &mut self.data[y * self.width + x0..y * self.width + x1];
            let bounds = &mut self.rows[y];
            for (i, cell) in row.iter_mut().enumerate() {
                if *cell == 255 {
                    continue;
                }
                let x = x0 + i;
                let d = (x as f32 + 0.5 - dab.x).hypot(dy) / dab.radius;
                let cover = if d >= 1.0 {
                    0.0
                } else if d <= hardness {
                    1.0
                } else {
                    (1.0 - d) / (1.0 - hardness)
                };
                let add = (f32::from(255 - *cell) * cover * dab.flow).round() as u8;
                if add != 0 {
                    if *cell == 0 {
                        bounds[0] = bounds[0].min(x as u16);
                        bounds[1] = bounds[1].max((x + 1) as u16);
                    }
                    *cell = cell.saturating_add(add);
                }
            }
        }
    }
}

/// The example pack shipped with this crate.
pub const EXAMPLE_PACK: &str = include_str!("../examples/retouch-brushes.json");

/// Loads the example pack, paints a pressure ramp with each brush, and reports the result.
pub fn demo() -> String {
    let pack = match Pack::load(EXAMPLE_PACK, &KNOWN_CAPABILITIES) {
        Ok(pack) => pack,
        Err(e) => return format!("brush pack refused: {e:?}"),
    };
    let stroke: Vec<StrokePoint> = (0..=8).map(|i| StrokePoint { x: 4.0 + i as f32 * 3.0, y: 16.0, pressure: i as f32 / 8.0 }).collect();
    let mut lines = vec![format!("pack '{}' with {} brushes", pack.name, pack.brushes.len())];
    for brush in &pack.brushes {
        let result = Mask::new(32, 32).and_then(|mut mask| {
            let dabs = brush.paint(&mut mask, &stroke)?;
            let covered = mask.data().iter().filter(|&&v| v > 0).count();
            let peak = mask.data().iter().copied().max().unwrap_or(0);
            Ok(format!("{}: {dabs} dabs, {covered} px covered, peak {peak}", brush.name()))
        });
        lines.push(result.unwrap_or_else(|e| format!("{}: refused {e:?}", brush.name())));
    }
    let refused = Pack::load(EXAMPLE_PACK, &["mask.paint"]);
    lines.push(format!("host without pressure: {refused:?}"));
    lines.join("\n")
}

#[cfg(test)]
mod bounds {
    use super::*;

    #[test]
    fn span_follows_actual_nonzero_coverage_even_at_clipped_edges() {
        let pack = Pack::load(EXAMPLE_PACK, &KNOWN_CAPABILITIES).unwrap();
        let points = [-2.0, 11.0, 31.9, 40.0].map(|x| vec![StrokePoint { x, y: 7.0, pressure: 0.45 }]);
        let brush = &pack.brushes()[0];
        let mask = brush.coverage(32, 32, &points, [0.0, 0.0]).unwrap();
        let mut expected = Mask::new(32, 32).unwrap();
        for stroke in &points {
            brush.paint(&mut expected, stroke).unwrap();
        }
        assert_eq!(mask, expected);
        for (y, row) in mask.data().as_chunks::<32>().0.iter().enumerate() {
            let a = row.iter().position(|&v| v > 0);
            let b = row.iter().rposition(|&v| v > 0);
            assert_eq!(mask.painted_span(y), a.zip(b).map(|(a, b)| a..b + 1));
        }
        assert_eq!(mask.painted_span(32), None);
    }
}
