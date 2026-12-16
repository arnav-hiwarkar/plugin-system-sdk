use super::{Draft, Node};
use crate::recipe::API;

macro_rules! operators {
    (readers { $($reader:ident $keyword:literal $info:literal),+ $(,)? } $($op:ident $word:literal ($($arg:ident),+) $help:literal),+ $(,)?) => {
        /// The author palette. Each operator has a fixed number of input ports.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Op { Source, Position, Value, Vector, Slider, Color, $($reader),+, $($op),+ }

        impl Op {
            pub const ALL: &'static [Self] = &[Self::Source,Self::Position,Self::Value,Self::Vector,Self::Slider,Self::Color,$(Self::$reader),+,$(Self::$op),+];

            pub fn portrait_only(self)->bool {
                matches!(self, Self::Position | Self::Uv | Self::Reference | Self::RefAlpha | Self::SecondReference | Self::SecondAlpha | Self::Offset | Self::Original | Self::Mean | Self::Detail | Self::Slope | Self::Coverage)
            }

            pub fn formation_only(self) -> bool {
                self == Self::Time
            }

            pub fn pulse_only(self) -> bool {
                matches!(self, Self::Meter | Self::Tones | Self::Shot | Self::Previous | Self::Next | Self::PreviousTones | Self::NextTones)
            }

            pub fn name(self) -> &'static str {
                match self {
                    Self::Source => "source", Self::Position => "position", Self::Value => "value",
                    Self::Vector => "vector", Self::Slider => "slider", Self::Color=>"color", $(Self::$reader=>$keyword,)+ $(Self::$op => $word),+
                }
            }

            pub fn help(self) -> &'static str {
                match self {
                    Self::Source => "The adapter's input, such as color, time or microphone levels.",
                    Self::Position => "Pixel coordinates about the center of the selection, with y pointing up.",
                    Self::Value => "One number repeated across the three channels.",
                    Self::Vector => "Three numbers such as RGB or a point in space.",
                    Self::Color => "Expose a labeled RGB color picker in the editor.",
                    Self::Slider => "Expose a bounded number as a control in the editor.",
                    $(Self::$reader=>$info,)+
                    $(Self::$op => $help),+
                }
            }

            pub fn ports(self) -> &'static [&'static str] {
                match self {
                    Self::Source | Self::Position | Self::Value | Self::Vector | Self::Slider | Self::Color $(| Self::$reader)+ => &[],
                    $(Self::$op => &[$(stringify!($arg)),+]),+
                }
            }

            pub(super) fn parse(args: &[&str], get: impl Fn(&str) -> Result<u8,String>) -> Result<Node,String> {
                match args {
                    $([$keyword]=>Ok(Node::$reader),)+
                    $([$word,$($arg),+] => Ok(Node::$op($(get($arg)?),+)),)+
                    _ => Err(format!("Unknown operation or wrong number of arguments in {:?}.",args.join(" "))),
                }
            }

            fn unpack(node:Node, inputs:&mut [u8;3]) -> (Self,[f32;3]) {
                match node {
                    Node::Source => (Self::Source,[0.0;3]),
                    Node::Position => (Self::Position,[0.0;3]),
                    $(Node::$reader => (Self::$reader,[0.0;3]),)+
                    Node::Constant([a,b,c]) if a==b && b==c => (Self::Value,[a;3]),
                    Node::Constant(v) => (Self::Vector,v),
                    $(Node::$op($($arg),+) => {
                        let args=[$($arg),+];
                        inputs[..args.len()].copy_from_slice(&args);
                        (Self::$op,[0.0;3])
                    }),+
                }
            }
        }
    };
}

operators! {
    readers {
        Uv "uv" "Normalized pixel center within the selection bounds. X runs right and Y runs down.",
        Reference "reference" "Color of the explicitly selected second layer over the original target, using reference alpha.",
        SecondReference "second" "Second read-only donor over the original target. Requires reference or refalpha.",
        SecondAlpha "secondalpha" "Opacity of the second donor within the selection. Requires reference or refalpha.",
        RefAlpha "refalpha" "Opacity of the selected reference layer, zero outside the selected target.",
        Previous "previous" "Mean RGB one frame earlier in the same shot. Repeat the current frame at a boundary.",
        Next "next" "Mean RGB one frame later in the same shot. Repeat the current frame at a boundary.",
        PreviousTones "previous_tones" "Tonal measurements one frame earlier, within the shot.",
        NextTones "next_tones" "Tonal measurements one frame later, within the shot.",
        Time "time" "Normalized time from the first frame to the last visible frame. Source still gives object order." ,
        Meter "meter" "Frame mean RGB in linear Rec.709, weighted by opacity.",
        Tones "tones" "Share of dark cells, share of bright cells and exposure range divided by 12 stops.",
        Shot "shot" "Local shot progress, first-frame flag and last-frame flag.",
        Original "original" "Straight RGB from the selected layer before detail or tone adjustment.",
        Mean "mean" "Local average RGB weighted by selection and opacity at the current radius.",
        Detail "detail" "Signed difference between original RGB and the local average.",
        Slope "slope" "Surface normal from brightness differences. Multiply x and y to vary relief.",
        Coverage "coverage" "Selection, brush coverage and original opacity as three unit values.",
    }
    Offset "offset" (delta) "Sample selected original RGB up to 64 pixels right and up per axis. Missing coverage keeps the current color.",
    X "x" (input) "Extract red or x and repeat it.",
    Y "y" (input) "Extract green or y and repeat it.",
    Z "z" (input) "Extract blue or z and repeat it.",
    Join "join" (x,y,z) "Take the first channel of each input.",
    Add "add" (left,right) "Add corresponding channels.",
    Sub "sub" (left,right) "Subtract right from left.",
    Mul "mul" (left,right) "Multiply corresponding channels.",
    Div "div" (top,bottom) "Divide each channel, returning zero near a zero denominator.",
    Min "min" (left,right) "Keep the smaller value in each channel.",
    Max "max" (left,right) "Keep the larger value in each channel.",
    Abs "abs" (input) "Take absolute values.",
    Sqrt "sqrt" (input) "Square root of each channel, zero for negatives.",
    Sin "sin" (angle) "Sine in radians.",
    Cos "cos" (angle) "Cosine in radians.",
    Rotate "rotate" (point,angle) "Rotate xy counterclockwise in radians. Keep z.",
    Dot "dot" (left,right) "Sum the three pairwise products and repeat the result.",
    Cross "cross" (left,right) "Form the perpendicular vector in three dimensions.",
    Length "length" (input) "Repeat the vector length.",
    Normalize "normalize" (input) "Keep direction with unit length, or zero near the origin.",
    Floor "floor" (input) "Round each channel down.",
    Fract "fract" (input) "Keep the part above the rounded-down value.",
    Distance "distance" (point,center) "Distance between two triples such as RGB colors or points in space.",
    BoxDistance "box" (point,extent) "Signed distance to a box centered at zero. Extent gives half sizes. Negative inside.",
    Segment "segment" (point,start,end) "Distance to the nearest point on a finite line segment.",
    Diffuse "diffuse" (normal,light) "Brightness from a surface normal and a direction toward a light. Back faces return zero.",
    Reflect "reflect" (incident,normal) "Mirror an incoming vector across a plane with the given normal.",
    Spin "spin" (point,axis,angle) "Right-handed rotation about an axis through zero. The first angle channel gives radians.",
    Polar "polar" (point) "XY to radius and counterclockwise turns from +X. Keep Z. The center has angle zero.",
    Cartesian "cartesian" (polar) "Radius and turns back to XY. Keep Z.",
    Fold "fold" (input) "Mirror each channel into 0–1. Repeat every two units.",
    Fractal "fractal" (point) "Blend four octaves of 3D noise, doubling frequency and halving gain.",
    Median "median" (first,second,third) "Take the middle of three values in each channel to suppress isolated spikes.",
    Curve "curve" (input,first,second) "Cubic from zero to one. The two inner control values set the tangent at each end.",
    Noise "noise" (point) "Smooth, repeatable 3D value noise. Multiply the point by a frequency to change its scale.",
    Hash "hash" (cell) "Get a repeatable number between 0 and 1 for each integer cell.",
    Step "step" (edge,input) "One when input reaches edge, zero below.",
    Smooth "smooth" (low,high,input) "Ease from zero to one between the two edges.",
    Outputs "outputs" (path,tint,shape) "Return path, tint and shape for Beacon or Formation. Pulse returns exposure weights, color and tone. Dialogue returns camera votes, microphone weights and fades.",
    Mix "mix" (from,to,amount) "Blend two inputs using an amount between 0 and 1.",
}

/// One step of a named program. Only the first op.ports().len() input indices are read.
/// A slider stores its default, minimum and maximum in that order.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub name: String,
    pub op: Op,
    pub inputs: [u8; 3],
    pub value: [f32; 3],
    pub label: String,
    pub kind: crate::ControlKind,
}

impl Block {
    pub const LIMIT: usize = craft_field::MAX_NODES;

    pub fn new(name: impl Into<String>, op: Op) -> Self {
        Self {
            name: name.into(),
            op,
            inputs: [0; 3],
            value: if op == Op::Slider { [0.5, 0.0, 1.0] } else { [0.0; 3] },
            label: String::new(),
            kind: Default::default(),
        }
    }

    /// Return a mask with bit i set for each required row i, including the chosen output.
    pub fn dependencies(blocks: &[Self], output: usize) -> Result<u128, String> {
        Self::dependencies_until(blocks, output, 0)
    }

    pub(super) fn dependencies_until(blocks: &[Self], output: usize, inputs: u128) -> Result<u128, String> {
        if output >= blocks.len() || blocks.len() > Self::LIMIT {
            return Err("Choose an output in a program of 1 to 128 blocks.".into());
        }
        let mut active = 1u128 << output;
        for i in (0..=output).rev() {
            if active & !inputs & (1u128 << i) == 0 {
                continue;
            }
            let block = &blocks[i];
            for &slot in &block.inputs[..block.op.ports().len()] {
                if usize::from(slot) >= i {
                    return Err(format!("Block {} needs an earlier input.", i + 1));
                }
                active |= 1u128 << slot;
            }
        }
        Ok(active)
    }

    /// Copy a single branch, preserving order and reconnecting each port to its new index.
    pub fn branch(blocks: &[Self], output: usize) -> Result<Vec<Self>, String> {
        let active = Self::dependencies(blocks, output)?;
        let mut result = Vec::with_capacity(active.count_ones() as usize);
        let mut remap = [0u8; Self::LIMIT];
        for (i, block) in blocks.iter().enumerate() {
            if active & (1u128 << i) == 0 {
                continue;
            }
            let mut copy = block.clone();
            for slot in &mut copy.inputs[..copy.op.ports().len()] {
                *slot = remap[usize::from(*slot)];
            }
            remap[i] = result.len() as u8;
            result.push(copy);
        }
        Ok(result)
    }

    pub(super) fn line(&self, prior: &[Self]) -> Result<String, String> {
        if self.name.contains('=') || self.name.trim() != self.name {
            return Err("Choose a variable name without spaces or punctuation.".into());
        }
        let mut line = format!("{} = {}", self.name, self.op.name());
        let [a, b, c] = self.value;
        match self.op {
            Op::Value => line.push_str(&format!(" {a}")),
            Op::Vector => line.push_str(&format!(" {a} {b} {c}")),
            Op::Slider => {
                let label = if self.label.is_empty() { &self.name } else { &self.label };
                line = format!("{} = {}", self.name, self.kind.expression(self.value, label)?);
            }
            Op::Color => {
                line.push_str(&format!(" {a} {b} {c}"));
                if !self.label.is_empty() {
                    if self.label.split_whitespace().collect::<Vec<_>>().join(" ") != self.label {
                        return Err("Use single spaces between words in slider labels.".into());
                    }
                    line.push(' ');
                    line.push_str(&self.label);
                }
            }
            _ => {
                for &index in &self.inputs[..self.op.ports().len()] {
                    let source = prior.get(usize::from(index)).ok_or("Connect each port to an earlier block.")?;
                    line.push(' ');
                    line.push_str(&source.name);
                }
            }
        }
        Ok(line)
    }
}

impl Draft {
    /// Recover named blocks from source or a fork. Numbered vector-axis bindings stay in JSON.
    pub fn blocks(&self) -> Result<Vec<Block>, String> {
        let recipe = self.recipe()?;
        if recipe.sliders.iter().any(|s| s.axis.is_some()) {
            return Err("Use Edit JSON for packages with sliders on individual vector channels.".into());
        }
        let Some(field) = recipe.field else { return Ok(Vec::new()) };
        let mut blocks = Vec::with_capacity(field.nodes.len());
        for (i, node) in field.nodes.into_iter().enumerate() {
            let name = self
                .program
                .as_ref()
                .and_then(|p| p.get(i))
                .and_then(|s| s.split_once('='))
                .map_or_else(|| format!("n{i}"), |(key, _)| key.trim().to_owned());
            let mut inputs = [0; 3];
            let (op, value) = Op::unpack(node, &mut inputs);
            let mut block = Block { name, op, inputs, value, label: String::new(), kind: Default::default() };
            if let Some(s) = recipe.sliders.iter().find(|s| usize::from(s.node) == i) {
                block.op = Op::Slider;
                block.kind = s.kind.clone();
                block.value = [value[0], s.min, s.max];
                block.label = s.label.clone();
            }
            if let Some(c) = recipe.colors.iter().find(|c| usize::from(c.node) == i) {
                block.op = Op::Color;
                block.label = c.label.clone();
            }
            blocks.push(block);
        }
        Ok(blocks)
    }

    /// Eliminate unused blocks and share identical expressions, keeping the first name.
    /// Sliders and color pickers stay independent, including in stored variations.
    pub fn compact(&self) -> Result<Self, String> {
        let recipe = self.recipe()?;
        let field = recipe.field.as_ref().ok_or("Choose a draft with a program.")?;
        let independent = recipe.sliders.iter().map(|s| s.node).chain(recipe.colors.iter().map(|c| c.node));
        let map = field.compact_indices(independent)?;
        let mut blocks = Vec::with_capacity(field.nodes.len());
        for (i, mut block) in self.blocks()?.into_iter().enumerate() {
            if map[i] != Some(blocks.len() as u8) {
                continue;
            }
            for port in &mut block.inputs[..block.op.ports().len()] {
                *port = map[usize::from(*port)].ok_or("Missing input in the compact program.")?;
            }
            blocks.push(block);
        }
        let draft = self.with_blocks(&blocks)?;
        draft.recipe()?.pack()?;
        Ok(draft)
    }

    /// Promote a named intermediate result to the final output and drop unrelated blocks and controls.
    pub fn branch(&self, name: &str) -> Result<Self, String> {
        let blocks = self.blocks()?;
        let output = blocks.iter().position(|b| b.name == name).ok_or("Choose a block name from the source program.")?;
        self.with_blocks(&Block::branch(&blocks, output)?)
    }

    /// Build an editable copy. A rejected change cannot mutate the current source.
    pub fn with_blocks(&self, blocks: &[Block]) -> Result<Self, String> {
        if blocks.len() > Block::LIMIT {
            return Err(format!("Use up to {} blocks.", Block::LIMIT));
        }
        let lines = blocks
            .iter()
            .enumerate()
            .map(|(i, b)| b.line(&blocks[..i]).map_err(|e| format!("Block {}. {e}", i + 1)))
            .collect::<Result<Vec<_>, _>>()?;
        let mut next = self.clone();
        next.program = (!lines.is_empty()).then_some(lines);
        next.field = None;
        next.sliders.clear();
        next.colors.clear();
        next.api = API;
        next.layout.retain(|label, style| {
            blocks.iter().any(|b| {
                let name = if b.label.is_empty() { &b.name } else { &b.label };
                b.op == Op::Slider && name == label && (!style.logarithmic || (b.kind.is_continuous() && b.value[1] > 0.0))
            })
        });
        next.project_variations()?;
        next.source()?;
        Ok(next)
    }
}
