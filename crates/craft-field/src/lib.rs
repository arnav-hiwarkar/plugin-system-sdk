//! A finite vector expression over a single pixel and its position.
//! Each instruction writes one register. Only earlier registers can be read.
//! Programs have no loops, external resources or arbitrary pixel addressing.

mod camera;
mod compute;
pub use camera::CameraFrame;
pub use compute::ComputePlan;
pub mod adjust;
pub mod audio;
pub mod beats;
pub mod bodies;
pub mod cues;
pub mod drift;
pub mod easing;
pub mod emitter;
pub mod filters;
pub mod flow;
pub mod formation;
pub mod frames;
pub mod fusion;
mod geometry;
pub mod guides;
mod layout;
pub mod matching;
pub mod matte;
pub mod mix;
pub mod pattern;
pub mod perspective;
pub mod quiet;
pub mod retouch;
pub mod reveal;
pub mod rig;
pub mod shake;
pub mod spectrum;
pub mod surfaces;
pub mod tracking;
pub use layout::{PlanCost, PortraitPlan};
mod raster;
mod timeline;
pub mod timing;
pub use raster::RasterRow;
pub use timeline::Timeline;
pub mod grade;
pub mod motion;
pub mod optics;

use serde::{Deserialize, Serialize};

pub const MAX_NODES: usize = 128;
pub const MAX_WORK: usize = 128 * 1024 * 1024;
const LANES: usize = 64;
const LIMIT: f32 = 65536.0;
type Vector = [f32; 3];
type Block = [Vector; LANES];

/// RGB triples or xyz vectors. Scalar results are broadcast to all three components.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Node {
    Source,
    Position,
    Constant(Vector),
    Add(u8, u8),
    Sub(u8, u8),
    Mul(u8, u8),
    Div(u8, u8),
    Sin(u8),
    Max(u8, u8),
    Min(u8, u8),
    Dot(u8, u8),
    Cross(u8, u8),
    Sqrt(u8),
    Abs(u8),
    Normalize(u8),
    Step(u8, u8),
    Mix(u8, u8, u8),
    X(u8),
    Y(u8),
    Z(u8),
    Join(u8, u8, u8),
    Cos(u8),
    Floor(u8),
    Fract(u8),
    Length(u8),
    Smooth(u8, u8, u8),
    Rotate(u8, u8),
    Hash(u8),
    Distance(u8, u8),
    BoxDistance(u8, u8),
    Segment(u8, u8, u8),
    Diffuse(u8, u8),
    Reflect(u8, u8),
    Spin(u8, u8, u8),
    Noise(u8),
    Outputs(u8, u8, u8),
    Original,
    Mean,
    Detail,
    Slope,
    Coverage,
    Offset(u8),
    Meter,
    Tones,
    Shot,
    Time,
    Reference,
    RefAlpha,
    SecondReference,
    SecondAlpha,
    Uv,
    Previous,
    Next,
    PreviousTones,
    NextTones,
    Polar(u8),
    Cartesian(u8),
    Fold(u8),
    Fractal(u8),
    Median(u8, u8, u8),
    Curve(u8, u8, u8),
}

impl Node {
    fn reads_meter(self) -> bool {
        matches!(self, Self::Meter | Self::Tones | Self::Shot | Self::Previous | Self::Next | Self::PreviousTones | Self::NextTones)
    }

    fn reads_raster(self) -> bool {
        matches!(
            self,
            Self::Original
                | Self::Mean
                | Self::Detail
                | Self::Slope
                | Self::Coverage
                | Self::Offset(_)
                | Self::Reference
                | Self::SecondReference
                | Self::RefAlpha
                | Self::SecondAlpha
                | Self::Uv
        )
    }

    pub fn version(self) -> u16 {
        use Node::*;
        match self {
            X(_) | Y(_) | Z(_) | Join(..) | Cos(_) | Floor(_) | Fract(_) | Length(_) | Smooth(..) | Rotate(..) | Hash(_) => 2,
            Distance(..) | BoxDistance(..) | Segment(..) | Diffuse(..) | Reflect(..) | Spin(..) | Noise(_) => 3,
            Outputs(..) => 4,
            Original | Mean | Detail | Slope | Coverage => 5,
            Offset(_) => 6,
            Meter | Tones | Shot => 7,
            Time => 8,
            SecondReference | SecondAlpha => 12,
            Reference | RefAlpha | Uv => 9,
            Previous | Next | PreviousTones | NextTones => 10,
            Polar(_) | Cartesian(_) | Fold(_) | Fractal(_) | Median(..) | Curve(..) => 11,
            _ => 1,
        }
    }

    /// Admission units per sample. Pre-v3 instructions keep their original cost.
    pub fn cost(self) -> usize {
        match self {
            Self::Distance(..) | Self::Coverage | Self::RefAlpha | Self::SecondAlpha | Self::Uv => 2,
            Self::Reference | Self::SecondReference => 4,
            Self::Mean | Self::Detail => 5,
            Self::Slope => 9,
            Self::Reflect(..) => 3,
            Self::BoxDistance(..) | Self::Diffuse(..) => 4,
            Self::Segment(..) => 5,
            Self::Spin(..) => 6,
            Self::Noise(_) => 12,
            Self::Offset(_) => 16,
            Self::Polar(_) | Self::Cartesian(_) => 6,
            Self::Fold(_) => 2,
            Self::Median(..) => 4,
            Self::Curve(..) => 6,
            Self::Fractal(_) => 52,
            _ => 1,
        }
    }

    fn inputs(self) -> ([u8; 3], usize) {
        use Node::*;
        match self {
            Source | Position | Original | Mean | Detail | Slope | Coverage | Meter | Tones | Shot | Time | Reference | RefAlpha
            | SecondReference | SecondAlpha | Uv | Previous | Next | PreviousTones | NextTones | Constant(_) => ([0; 3], 0),
            Sqrt(a) | Abs(a) | Sin(a) | Normalize(a) | X(a) | Y(a) | Z(a) | Cos(a) | Floor(a) | Fract(a) | Length(a) | Hash(a) | Noise(a)
            | Polar(a) | Cartesian(a) | Fold(a) | Fractal(a) | Offset(a) => ([a, 0, 0], 1),
            Add(a, b)
            | Div(a, b)
            | Sub(a, b)
            | Mul(a, b)
            | Max(a, b)
            | Min(a, b)
            | Dot(a, b)
            | Cross(a, b)
            | Step(a, b)
            | Rotate(a, b)
            | Distance(a, b)
            | BoxDistance(a, b)
            | Diffuse(a, b)
            | Reflect(a, b) => ([a, b, 0], 2),
            Median(a, b, c)
            | Curve(a, b, c)
            | Mix(a, b, c)
            | Join(a, b, c)
            | Smooth(a, b, c)
            | Segment(a, b, c)
            | Spin(a, b, c)
            | Outputs(a, b, c) => ([a, b, c], 3),
        }
    }
}

/// Position at pixel centers in a right-handed plane, y up. The shorter side spans two units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Field {
    pub version: u16,
    pub nodes: Vec<Node>,
}

/// A validated program’s admission budget. Native limits can further reduce the usable extent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldInfo {
    pub version: u16,
    pub nodes: usize,
    pub work_per_sample: usize,
    pub max_samples: usize,
    pub reads_source: bool,
    pub reads_mean: bool,
    pub reads_time: bool,
    live: u128,
}

/// Two extra normalized vectors per sample. Each adapter defines the three shape channels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Appearance {
    pub tint: Vector,
    pub shape: Vector,
}

/// Normalized, per-frame measurements. No pixels or media handles are available to a field.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameSignals {
    pub rgb: Vector,
    pub tones: Vector,
    pub shot: Vector,
}

#[derive(Clone, Copy)]
enum Context<'a> {
    Plain,
    Raster(RasterRow<'a>, [Option<&'a [[u8; 4]]>; 2], bool),
    Measurements(&'a [FrameSignals]),
    Time(f32),
}

impl Field {
    pub const MAX_REFERENCE_PIXELS: usize = 4 * 1024 * 1024;

    pub const MAX_TWO_REFERENCES: usize = Self::MAX_REFERENCE_PIXELS / 2;
    pub fn uses_second_reference(&self) -> bool {
        self.nodes.iter().any(|n| matches!(n, Node::SecondReference | Node::SecondAlpha))
    }

    pub fn uses_reference(&self) -> bool {
        self.nodes.iter().any(|n| matches!(n, Node::Reference | Node::RefAlpha))
    }

    pub fn uses_neighbors(&self) -> bool {
        self.nodes.iter().any(|n| matches!(n, Node::Previous | Node::Next | Node::PreviousTones | Node::NextTones))
    }

    pub fn uses_time(&self) -> bool {
        self.nodes.contains(&Node::Time)
    }

    pub fn uses_meter(&self) -> bool {
        self.nodes.iter().any(|n| n.reads_meter())
    }

    pub fn uses_raster(&self) -> bool {
        self.nodes.iter().any(|n| n.reads_raster())
    }

    pub fn has_outputs(&self) -> bool {
        matches!(self.nodes.last(), Some(Node::Outputs(..)))
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        if !matches!(self.version, 1..=13) {
            return Err("This host supports field versions 1 through 13.");
        }
        if !(1..=MAX_NODES).contains(&self.nodes.len()) {
            return Err("A field needs 1 to 128 nodes.");
        }
        if self.uses_second_reference() && !self.uses_reference() {
            return Err("Use the first reference before requesting a second one.");
        }
        if self.version < 13 && self.nodes.len() > 64 {
            return Err("More than 64 blocks require field v13.");
        }
        if self.version < 12 && self.nodes.len() > 32 {
            return Err("More than 32 blocks require field v12.");
        }
        if self.version >= 11 {
            let spatial = self.uses_raster() || self.nodes.contains(&Node::Position);
            if (self.version == 11 && !self.nodes.iter().any(|n| n.version() == 11))
                || (spatial && (self.uses_time() || self.uses_meter() || self.has_outputs()))
                || (self.uses_time() && self.uses_meter())
            {
                return Err("Choose a single compatible input family. Field v11 requires extended math.");
            }
        }
        if self.version == 10 && (!self.uses_neighbors() || self.uses_time() || self.uses_raster() || self.nodes.contains(&Node::Position)) {
            return Err("Field v10 needs adjacent frame signals and cannot read spatial or object inputs.");
        }
        if self.version == 9
            && (!(self.uses_reference() || self.nodes.contains(&Node::Uv)) || self.uses_time() || self.uses_meter() || self.has_outputs())
        {
            return Err("Field v9 needs selected UV or a reference layer and one RGB output.");
        }
        if self.version == 8 && (!self.uses_time() || self.uses_meter() || self.uses_raster() || self.nodes.contains(&Node::Position)) {
            return Err("Field v8 needs time and cannot read raster or frame measurements.");
        }
        if self.version == 7 && (!self.uses_meter() || self.uses_raster() || self.nodes.contains(&Node::Position)) {
            return Err("Field v7 needs frame measurements and cannot read selected pixels.");
        }
        if self.version == 6 && (!self.nodes.iter().any(|n| matches!(n, Node::Offset(_))) || self.has_outputs()) {
            return Err("Field v6 requires a selected offset sample and one RGB output.");
        }
        if self.version == 5 && (!self.uses_raster() || self.has_outputs()) {
            return Err("Field v5 requires raster inputs and one RGB output.");
        }
        if self.version == 4 && !self.has_outputs() {
            return Err("Field v4 must end with outputs path tint shape.");
        }
        for (slot, &node) in self.nodes.iter().enumerate() {
            if node.version() > self.version {
                return Err(match node.version() {
                    12 => "A second reference requires field version 12.",
                    11 => "Extended math requires field version 11.",
                    10 => "Adjacent frame signals require field version 10.",
                    9 => "Reference pixels and UV require field version 9.",
                    8 => "Object animation requires field version 8.",
                    7 => "Frame measurements require field version 7.",
                    6 => "Offset samples require field version 6.",
                    5 => "Raster inputs require field version 5.",
                    4 => "Multiple outputs require field version 4.",
                    3 => "This operation requires field version 3.",
                    _ => "This operation requires field version 2.",
                });
            }
            if matches!(node, Node::Outputs(..)) && slot + 1 != self.nodes.len() {
                return Err("Use outputs once, as the final block.");
            }
            let (args, count) = node.inputs();
            if matches!(node, Node::Constant(v) if !v.iter().all(|x| x.abs() <= LIMIT)) || args[..count].iter().any(|&r| usize::from(r) >= slot) {
                return Err("Use finite constants within ±65536 and refer only to earlier node numbers, starting at zero.");
            }
        }
        Ok(())
    }

    /// Includes every declared node, even when the final result no longer reads it.
    pub fn info(&self) -> Result<FieldInfo, &'static str> {
        self.validate()?;
        let work_per_sample = self.nodes.iter().map(|node| node.cost()).sum::<usize>();
        let mut live = 1u128 << (self.nodes.len() - 1);
        let mut reads_source = false;
        let mut reads_mean = false;
        for (i, &node) in self.nodes.iter().enumerate().rev() {
            if live & (1u128 << i) == 0 {
                continue;
            }
            reads_source |= node == Node::Source;
            reads_mean |= matches!(node, Node::Mean | Node::Detail);
            if matches!(node, Node::Outputs(..)) {
                live &= !(1u128 << i);
            }
            let (inputs, n) = node.inputs();
            for &slot in &inputs[..n] {
                live |= 1u128 << slot;
            }
        }
        Ok(FieldInfo {
            live,
            reads_source,
            reads_mean,
            reads_time: self.uses_time(),
            version: self.version,
            nodes: self.nodes.len(),
            work_per_sample,
            max_samples: (MAX_WORK / work_per_sample).min(if self.uses_second_reference() {
                Self::MAX_TWO_REFERENCES
            } else if self.uses_reference() {
                Self::MAX_REFERENCE_PIXELS
            } else {
                8192 * 8192
            }),
        })
    }

    /// Check the complete pixel and operation budget before reading source content.
    pub fn admit(&self, width: usize, height: usize) -> Result<(), &'static str> {
        self.admitted(width, height).map(drop)
    }

    fn admitted(&self, width: usize, height: usize) -> Result<FieldInfo, &'static str> {
        let budget = self.info()?;
        if !(1..=8192).contains(&width) || !(1..=8192).contains(&height) || width * height > budget.max_samples {
            return Err("Field exceeds the pixel or operation limit. Choose a smaller area.");
        }
        Ok(budget)
    }

    /// Scratch is at most 96 KiB, reused across spans.
    pub fn prepare(&self, width: usize, height: usize) -> Result<Kernel<'_>, &'static str> {
        if self.has_outputs() {
            return Err("Choose an adapter that accepts path, tint and shape.");
        }
        if self.uses_time() {
            return Err("Supply normalized time through a timeline.");
        }
        if self.uses_meter() {
            return Err("Supply per-frame signals for this program.");
        }
        if self.uses_raster() {
            return Err("Use a Portrait kernel with a selected raster.");
        }
        self.kernel(width, height)
    }

    pub fn prepare_portrait(&self, width: usize, height: usize) -> Result<Kernel<'_>, &'static str> {
        if self.uses_time() || self.uses_meter() || self.has_outputs() {
            return Err("Portrait requires one RGB output without time or frame signals.");
        }
        self.kernel(width, height)
    }

    /// Evaluate a normalized series and its extra outputs in one traversal. Shared nodes run once.
    pub fn series(&self, path: &mut [Vector], appearance: &mut [Appearance]) -> Result<(), &'static str> {
        self.prepare_series(path.len())?.evaluate(path, appearance)
    }

    /// Reuse a validated three-output calculation across fixed-size batches.
    pub fn prepare_series(&self, width: usize) -> Result<SeriesKernel<'_>, &'static str> {
        if self.uses_time() || self.uses_meter() || self.uses_raster() || !self.has_outputs() || self.nodes.contains(&Node::Position) {
            return Err("Use a non-spatial outputs program with three vector results.");
        }
        self.kernel(width, 1).map(SeriesKernel)
    }

    /// Evaluate one exposure rule with optional color and tone outputs over a bounded shot series.
    pub fn metered(&self, input: &mut [Vector], signals: &[FrameSignals], extra: Option<&mut [Appearance]>) -> Result<(), &'static str> {
        if !self.uses_meter()
            || input.len() != signals.len()
            || self.has_outputs() != extra.is_some()
            || extra.as_ref().is_some_and(|out| out.len() != input.len())
        {
            return Err("Match the frame count and the declared number of outputs.");
        }
        let mut kernel = self.kernel(input.len(), 1)?;
        if signals.iter().any(|frame| [frame.rgb, frame.tones, frame.shot].into_iter().flatten().any(|v| !(0.0..=1.0).contains(&v))) {
            return Err("Use normalized frame measurements.");
        }
        if self.uses_neighbors() && (signals.len() > 360 || signals.iter().any(|s| s.shot[1..].iter().any(|&f| f != 0.0 && f != 1.0))) {
            return Err("Use at most 360 frames and binary shot boundary flags.");
        }
        kernel.evaluate(0, input, extra, Context::Measurements(signals))
    }

    /// Validate and charge the entire series but evaluate only the first output branch.
    /// Useful when the artist declined separate permission for the other outputs.
    pub fn prepare_primary(&self, width: usize) -> Result<Kernel<'_>, &'static str> {
        let mut info = self.admitted(width, 1)?;
        let Some(&Node::Outputs(root, _, _)) = self.nodes.last() else {
            return Err("A series must end in outputs.");
        };
        if self.uses_time() || self.uses_meter() || self.uses_raster() || self.nodes.contains(&Node::Position) {
            return Err("Use a non-spatial series.");
        }
        let nodes = &self.nodes[..=usize::from(root)];
        info.live = 1u128 << root;
        info.reads_source = false;
        for (i, &node) in nodes.iter().enumerate().rev() {
            if info.live & (1u128 << i) == 0 {
                continue;
            }
            info.reads_source |= node == Node::Source;
            let (args, n) = node.inputs();
            for &a in &args[..n] {
                info.live |= 1u128 << a;
            }
        }
        self.prepared(width, 1, info, nodes)
    }

    fn kernel(&self, width: usize, height: usize) -> Result<Kernel<'_>, &'static str> {
        let info = self.admitted(width, height)?;
        self.prepared(width, height, info, &self.nodes)
    }

    fn prepared<'a>(&'a self, width: usize, height: usize, info: FieldInfo, nodes: &'a [Node]) -> Result<Kernel<'a>, &'static str> {
        let layout = layout::Layout::new(nodes, info.live, 0);
        Ok(self.bind_layout([width, height], info, nodes, layout, vec![[[0.0; 3]; LANES]; layout.count]))
    }

    fn bind_layout<'a>(
        &'a self,
        [width, height]: [usize; 2],
        info: FieldInfo,
        nodes: &'a [Node],
        layout: layout::Layout,
        registers: Vec<Block>,
    ) -> Kernel<'a> {
        Kernel {
            needs_source: info.reads_source,
            needs_mean: info.reads_mean,
            raster: self.uses_raster(),
            reference: self.uses_reference(),
            second_reference: self.uses_second_reference(),
            active: layout.active,
            nodes,
            width,
            height,
            scale: 1.0 / width.min(height) as f32,
            registers,
            layout,
        }
    }
}

/// Prepared for one image extent. Evaluate complete rows into private normalized RGB.
pub struct Kernel<'a> {
    raster: bool,
    reference: bool,
    second_reference: bool,
    needs_mean: bool,
    needs_source: bool,
    active: u128,
    layout: layout::Layout,
    nodes: &'a [Node],
    width: usize,
    height: usize,
    scale: f32,
    registers: Vec<Block>,
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    if a == b {
        return if x >= a { 1.0 } else { 0.0 };
    }
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn dot(x: Vector, y: Vector) -> f32 {
    x[0] * y[0] + x[1] * y[1] + x[2] * y[2]
}

fn map(out: &mut [Vector], f: impl Fn(usize) -> Vector) {
    for (i, value) in out.iter_mut().enumerate() {
        *value = f(i).map(|x| x.clamp(-LIMIT, LIMIT));
    }
}

pub struct SeriesKernel<'a>(Kernel<'a>);

impl SeriesKernel<'_> {
    /// Inputs and all three destinations must cover the prepared batch.
    pub fn evaluate(&mut self, input: &mut [Vector], extra: &mut [Appearance]) -> Result<(), &'static str> {
        if input.len() != extra.len() {
            return Err("Match all three output lengths.");
        }
        self.0.evaluate(0, input, Some(extra), Context::Plain)
    }
}

impl Kernel<'_> {
    /// The caller supplies a private row. Reject invalid input before modifying it.
    pub fn row(&mut self, y: usize, pixels: &mut [Vector]) -> Result<(), &'static str> {
        if self.raster {
            return Err("Provide the selected raster and coverage.");
        }
        self.evaluate(y, pixels, None, Context::Plain)
    }

    pub fn needs_source(&self) -> bool {
        self.needs_source
    }

    pub fn needs_mean(&self) -> bool {
        self.needs_mean
    }

    pub fn portrait_row(&mut self, y: usize, pixels: &mut [Vector], inputs: RasterRow<'_>) -> Result<(), &'static str> {
        self.portrait_with_reference(y, pixels, inputs, None)
    }

    /// The second raster is read-only and must match the reviewed target bounds exactly.
    pub fn portrait_with_reference(
        &mut self,
        y: usize,
        pixels: &mut [Vector],
        inputs: RasterRow<'_>,
        reference: Option<&[[u8; 4]]>,
    ) -> Result<(), &'static str> {
        self.portrait_with_layers(y, pixels, inputs, [reference, None])
    }

    /// Only reviewed donors may be supplied. They share the selected target extent.
    pub fn portrait_with_layers(
        &mut self,
        y: usize,
        pixels: &mut [Vector],
        inputs: RasterRow<'_>,
        reference: [Option<&[[u8; 4]]>; 2],
    ) -> Result<(), &'static str> {
        self.raster_row(y, pixels, inputs, reference, false)
    }

    /// Compute only spans with a visible destination. Ignore all uncovered outputs.
    /// Full source, neighborhood and reference coordinates remain available for reads.
    pub fn portrait_selected(
        &mut self,
        y: usize,
        pixels: &mut [Vector],
        inputs: RasterRow<'_>,
        reference: [Option<&[[u8; 4]]>; 2],
    ) -> Result<(), &'static str> {
        self.raster_row(y, pixels, inputs, reference, true)
    }

    fn raster_row(
        &mut self,
        y: usize,
        pixels: &mut [Vector],
        inputs: RasterRow<'_>,
        reference: [Option<&[[u8; 4]]>; 2],
        visible_only: bool,
    ) -> Result<(), &'static str> {
        if reference.map(|r| r.is_some()) != [self.reference, self.second_reference]
            || reference.iter().flatten().any(|p| p.len() != self.width * self.height)
        {
            return Err("Supply exactly the reviewed references at the same extent as the target.");
        }
        if !inputs.valid(self.width, self.height, self.needs_mean) {
            return Err("Selection, mean and brush inputs must match the raster.");
        }
        self.evaluate(y, pixels, None, Context::Raster(inputs, reference, visible_only))
    }

    fn evaluate(
        &mut self,
        y: usize,
        pixels: &mut [Vector],
        mut appearance: Option<&mut [Appearance]>,
        context: Context<'_>,
    ) -> Result<(), &'static str> {
        if y >= self.height || pixels.len() != self.width || pixels.as_flattened().iter().any(|v| !(0.0..=1.0).contains(v)) {
            return Err("Expected one full row of normalized RGB.");
        }
        let layout = &self.layout;
        let fy = (self.height as f32 - (2 * y + 1) as f32) * self.scale;
        for (block, src) in pixels.chunks_mut(LANES).enumerate() {
            let left = block * LANES;
            if let Context::Raster(raster, _, true) = context {
                let start = y * self.width + left;
                if !(0..src.len()).any(|i| {
                    let m = raster.selection[start + i];
                    m != 0 && raster.source[start + i][3] != 0 && raster.brush.is_none_or(|b| u16::from(b[left + i]) * u16::from(m) >= 128)
                }) {
                    continue;
                }
            }
            let mut active = self.active;
            self.active = layout.active & layout.varying;
            while active != 0 {
                let index = active.trailing_zeros() as usize;
                active &= active - 1;
                let node = self.nodes[index];
                use Node::*;
                let (inputs, outputs) = self.registers.split_at_mut(layout.slot(index as u8));
                let invariant = layout.per_lane & (1 << index) == 0;
                let len = if invariant { 1 } else { src.len() };
                let out = &mut outputs[0][..len];
                let read = |r: u8, i: usize| inputs[layout.slot(r)][i];
                macro_rules! binary {
                    ($a:ident, $b:ident, $op:expr) => {
                        map(out, |i| {
                            let (x, y) = (read($a, i), read($b, i));
                            std::array::from_fn(|c| ($op)(x[c], y[c]))
                        })
                    };
                }
                match node {
                    Outputs(..) => return Err("Outputs must be terminal."),
                    Original | Mean | Detail | Slope | Coverage => {
                        let Context::Raster(raster, _, _) = context else { return Err("Missing Portrait raster.") };
                        raster.read(node, y, left, self.width, out)?;
                    }
                    Reference | RefAlpha | SecondReference | SecondAlpha => {
                        let index = usize::from(matches!(node, SecondReference | SecondAlpha));
                        let Context::Raster(raster, layers, _) = context else {
                            return Err("Missing Portrait raster.");
                        };
                        let Some(layer) = layers[index] else {
                            return Err("Missing selected reference layer.");
                        };
                        raster.reference(layer, node, y * self.width + left, out);
                    }
                    Uv => {
                        let height = self.height as f32;
                        let width = self.width as f32;
                        map(out, |i| [(left as f32 + i as f32 + 0.5) / width, (y as f32 + 0.5) / height, 0.0]);
                    }
                    Previous | Next | PreviousTones | NextTones => {
                        let Context::Measurements(frames) = context else {
                            return Err("Missing neighboring frames.");
                        };
                        let prior = matches!(node, Previous | PreviousTones);
                        let tone = matches!(node, PreviousTones | NextTones);
                        for (i, value) in out.iter_mut().enumerate() {
                            let index = left + i;
                            let here = &frames[index];
                            let selected = if prior {
                                index.checked_sub(1).map(|n| &frames[n]).filter(|f| here.shot[1] == 0.0 && f.shot[2] == 0.0)
                            } else {
                                frames.get(index + 1).filter(|f| here.shot[2] == 0.0 && f.shot[1] == 0.0)
                            }
                            .unwrap_or(here);
                            *value = if tone { selected.tones } else { selected.rgb };
                        }
                    }
                    Time => {
                        let Context::Time(time) = context else { return Err("Missing animation time.") };
                        out.fill([time; 3]);
                    }
                    Meter | Tones | Shot => {
                        let Context::Measurements(frames) = context else { return Err("Missing Pulse measurements.") };
                        for (value, sample) in out.iter_mut().zip(&frames[left..]) {
                            *value = match node {
                                Meter => sample.rgb,
                                Tones => sample.tones,
                                _ => sample.shot,
                            };
                        }
                    }
                    Offset(delta) => {
                        let Context::Raster(raster, _, _) = context else { return Err("Missing Portrait raster.") };
                        for (i, value) in out.iter_mut().enumerate() {
                            *value = raster.offset(self.width, self.height, left + i, y, read(delta, i));
                        }
                    }
                    Source => out.copy_from_slice(src),
                    Position => map(out, |i| [((2 * (left + i) + 1) as f32 - self.width as f32) * self.scale, fy, 0.0]),
                    Constant(v) => out.fill(v),
                    Add(a, b) => binary!(a, b, |x, y| x + y),
                    Sub(a, b) => binary!(a, b, |x, y| x - y),
                    Mul(a, b) => binary!(a, b, |x, y| x * y),
                    Div(a, b) => binary!(a, b, |x: f32, y: f32| if y.abs() < 1e-8 { 0.0 } else { x / y }),
                    X(a) => map(out, |i| [read(a, i)[0]; 3]),
                    Y(a) => map(out, |i| [read(a, i)[1]; 3]),
                    Z(a) => map(out, |i| [read(a, i)[2]; 3]),
                    Join(a, b, c) => map(out, |i| [read(a, i)[0], read(b, i)[0], read(c, i)[0]]),
                    Cos(a) => map(out, |i| read(a, i).map(f32::cos)),
                    Floor(a) => map(out, |i| read(a, i).map(f32::floor)),
                    Fract(a) => map(out, |i| read(a, i).map(|x| x - x.floor())),
                    Length(a) => map(out, |i| {
                        let v = read(a, i);
                        [dot(v, v).sqrt(); 3]
                    }),
                    Polar(a) => map(out, |i| geometry::polar(read(a, i))),
                    Cartesian(a) => map(out, |i| geometry::cartesian(read(a, i))),
                    Fold(a) => map(out, |i| read(a, i).map(|x| 1.0 - (x.rem_euclid(2.0) - 1.0).abs())),
                    Fractal(a) => map(out, |i| [geometry::fractal(read(a, i)); 3]),
                    Median(a, b, c) => map(out, |i| {
                        let (x, y, z) = (read(a, i), read(b, i), read(c, i));
                        std::array::from_fn(|j| x[j].min(y[j]).max(z[j].min(x[j].max(y[j]))))
                    }),
                    Curve(a, b, c) => map(out, |i| {
                        let (x, y, z) = (read(a, i), read(b, i), read(c, i));
                        std::array::from_fn(|j| {
                            let t = x[j].clamp(0.0, 1.0);
                            let s = 1.0 - t;
                            t * (3.0 * s * (s * y[j] + t * z[j]) + t * t)
                        })
                    }),
                    Hash(a) => map(out, |i| [geometry::hash_cell(read(a, i).map(|x| x.floor() as i32)); 3]),
                    Noise(a) => map(out, |i| [geometry::noise(read(a, i)); 3]),
                    Distance(a, b) => map(out, |i| [geometry::distance(read(a, i), read(b, i)); 3]),
                    BoxDistance(a, b) => map(out, |i| [geometry::box_distance(read(a, i), read(b, i)); 3]),
                    Segment(a, b, c) => map(out, |i| [geometry::segment(read(a, i), read(b, i), read(c, i)); 3]),
                    Diffuse(a, b) => map(out, |i| [geometry::diffuse(read(a, i), read(b, i)); 3]),
                    Reflect(a, b) => map(out, |i| geometry::reflect(read(a, i), read(b, i))),
                    Spin(a, b, c) => {
                        if layout.per_lane & ((1u128 << b) | (1u128 << c)) == 0 {
                            let rotation = geometry::Rotation::new(read(b, 0), read(c, 0)[0]);
                            map(out, |i| rotation.apply(read(a, i)));
                        } else {
                            map(out, |i| geometry::Rotation::new(read(b, i), read(c, i)[0]).apply(read(a, i)));
                        }
                    }
                    Rotate(a, b) => {
                        let rotate = |[x, y, z]: Vector, (s, c): (f32, f32)| [x * c - y * s, x * s + y * c, z];
                        if layout.per_lane & (1 << b) == 0 {
                            let angle = read(b, 0)[0].sin_cos();
                            map(out, |i| rotate(read(a, i), angle));
                        } else {
                            map(out, |i| rotate(read(a, i), read(b, i)[0].sin_cos()));
                        }
                    }
                    Smooth(a, b, t) => map(out, |i| {
                        let (x, y, w) = (read(a, i), read(b, i), read(t, i));
                        std::array::from_fn(|c| smooth(x[c], y[c], w[c]))
                    }),
                    Sin(a) => map(out, |i| read(a, i).map(f32::sin)),
                    Max(a, b) => binary!(a, b, f32::max),
                    Min(a, b) => binary!(a, b, f32::min),
                    Step(a, b) => binary!(a, b, |edge, x| if x >= edge { 1.0 } else { 0.0 }),
                    Dot(a, b) => map(out, |i| [dot(read(a, i), read(b, i)); 3]),
                    Cross(a, b) => map(out, |i| {
                        let ([x, y, z], [u, v, w]) = (read(a, i), read(b, i));
                        [y * w - z * v, z * u - x * w, x * v - y * u]
                    }),
                    Sqrt(a) => map(out, |i| read(a, i).map(|v| v.max(0.0).sqrt())),
                    Abs(a) => map(out, |i| read(a, i).map(f32::abs)),
                    Normalize(a) => map(out, |i| {
                        let x = read(a, i);
                        let len = dot(x, x).sqrt();
                        if len > 1e-8 { x.map(|v| v / len) } else { [0.0; 3] }
                    }),
                    Mix(a, b, t) => map(out, |i| {
                        let (x, y, w) = (read(a, i), read(b, i), read(t, i));
                        std::array::from_fn(|c| x[c] + (y[c] - x[c]) * w[c].clamp(0.0, 1.0))
                    }),
                }
                if invariant {
                    let value = outputs[0][0];
                    outputs[0][1..self.width.min(LANES)].fill(value);
                }
            }
            let unit = |v: Vector| v.map(|x| x.clamp(0.0, 1.0));
            let last = self.nodes.len() - 1;
            if let (Node::Outputs(a, b, c), Some(extra)) = (self.nodes[last], appearance.as_deref_mut()) {
                let [path, tint, shape] = [a, b, c].map(|r| &self.registers[layout.slot(r)]);
                for (i, pixel) in src.iter_mut().enumerate() {
                    *pixel = unit(path[i]);
                    extra[left + i] = Appearance { tint: unit(tint[i]), shape: unit(shape[i]) };
                }
            } else {
                for (pixel, value) in src.iter_mut().zip(&self.registers[layout.slot(last as u8)]) {
                    *pixel = unit(*value);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod sparse {
    use super::*;
    #[test]
    fn partial_first_span_populates_all_lanes_for_the_next_row() {
        let field = Field { version: 1, nodes: vec![Node::Constant([0.75; 3])] };
        let mut kernel = field.prepare_portrait(65, 2).unwrap();
        let source = [[255; 4]; 130];
        let mut selection = [255; 130];
        selection[..64].fill(0);
        let input = RasterRow { source: &source, selection: &selection, brush: None, mean: &[] };
        let mut row = [[0.0; 3]; 65];
        kernel.portrait_selected(0, &mut row, input, [None, None]).unwrap();
        assert_eq!(row[64], [0.75; 3]);
        kernel.portrait_selected(1, &mut row, input, [None, None]).unwrap();
        assert_eq!(row, [[0.75; 3]; 65]);
    }
    #[test]
    fn primary_branch_retains_shared_inputs_and_drops_independent_outputs() {
        let field =
            Field { version: 4, nodes: vec![Node::Source, Node::Constant([0.5; 3]), Node::Mul(0, 1), Node::Sub(1, 2), Node::Outputs(2, 3, 0)] };
        let mut kernel = field.prepare_primary(2).unwrap();
        let mut row = [[1.0; 3], [0.25; 3]];
        assert_eq!(kernel.layout.count, 3);
        kernel.row(0, &mut row).unwrap();
        assert_eq!(row, [[0.5; 3], [0.125; 3]]);
    }

    #[test]
    fn wide_fields_keep_high_dependencies_and_charge_all_samples() {
        let mut field = Field { version: 13, nodes: vec![Node::Source] };
        field.nodes.extend((0..127).map(Node::Abs));
        let info = field.info().unwrap();
        assert_eq!(info.nodes, 128);
        assert_eq!(info.live, u128::MAX);
        assert!(field.admit(2048, 2048).is_err());
        let mut pixels = [[0.25, 0.5, 0.75]];
        field.prepare(1, 1).unwrap().row(0, &mut pixels).unwrap();
        assert_eq!(pixels, [[0.25, 0.5, 0.75]]);
        field.version = 12;
        assert!(field.info().is_err());
        field.version = 13;
        field.nodes.push(Node::Abs(127));
        assert!(field.info().is_err());
    }
}
