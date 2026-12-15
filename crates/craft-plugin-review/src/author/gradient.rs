use super::{
    Draft, Reference,
    blocks::{Block, Op},
    combine::push,
};
use serde::{Deserialize, Serialize};

mod recover;

/// Location in the unit interval and normalized display RGB. A label exposes the color to the editor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stop {
    pub at: f32,
    pub rgb: [f32; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// How the gradient travels between neighboring colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Interpolation {
    Linear,
    Smooth,
    Nearest,
}

/// A gradient file carries colors only. Its destination chooses the sample coordinate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GradientInput {
    Automatic,
    Across,
    Down,
    Radius,
    Detail,
}

impl GradientInput {
    pub fn supports(self, op: Reference) -> bool {
        op == Reference::Portrait
            || (self == Self::Automatic && matches!(op, Reference::Grade | Reference::Mend | Reference::Beacon | Reference::Formation))
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    schema: String,
    interpolation: Interpolation,
    stops: Vec<Stop>,
}

/// A reusable, validated color map. Authoring lowers it to ordinary bounded field instructions.
#[derive(Debug, Clone, PartialEq)]
pub struct Gradient {
    interpolation: Interpolation,
    stops: Vec<Stop>,
}

impl Gradient {
    pub const MAX_BYTES: usize = 4096;
    pub const MAX_STOPS: usize = 6;
    pub const MIN_GAP: f32 = 0.001;
    const SCHEMA: &'static str = "craft.gradient.1";

    /// Start with three editable colors and eased transitions.
    pub fn starter() -> Result<Self, String> {
        Self::read(include_bytes!("../../../../examples/gradients/Sunrise.gradient.json"))
    }

    /// Copy a gradient from an editable source or canonical recipe package.
    pub fn extract(bytes: &[u8]) -> Result<(Self, GradientInput), String> {
        let draft = if bytes.starts_with(b"PK") {
            let crate::ReviewedPackage::Recipe { recipe, .. } = crate::ReviewedPackage::read(bytes)? else {
                return Err("Choose a recipe package with a gradient.".into());
            };
            Draft::from(*recipe)
        } else {
            Draft::read(bytes)?
        };
        draft.gradient()
    }

    pub fn new(interpolation: Interpolation, stops: Vec<Stop>) -> Result<Self, String> {
        if !(2..=Self::MAX_STOPS).contains(&stops.len()) || stops.first().is_none_or(|s| s.at != 0.0) || stops.last().is_none_or(|s| s.at != 1.0) {
            return Err("Use two to six stops, starting at 0 and ending at 1.".into());
        }
        let mut labels = Vec::<&str>::new();
        for (i, stop) in stops.iter().enumerate() {
            if !(0.0..=1.0).contains(&stop.at) || (i > 0 && stop.at - stops[i - 1].at < Self::MIN_GAP - f32::EPSILON) {
                return Err("Put stops in ascending order, at least 0.001 apart.".into());
            }
            if !stop.rgb.iter().all(|x| (0.0..=1.0).contains(x)) {
                return Err(format!("Use unit RGB at stop {}.", i + 1));
            }
            if let Some(label) = &stop.label {
                if !crate::controls::label_ok(label)
                    || label.split_whitespace().collect::<Vec<_>>().join(" ") != *label
                    || labels.iter().any(|l| l.eq_ignore_ascii_case(label))
                {
                    return Err("Give each exposed color a unique label of 1–32 characters with single spaces.".into());
                }
                labels.push(label);
            }
        }
        if labels.len() > 4 {
            return Err("Expose up to four colors. Keep the other stops fixed.".into());
        }
        Ok(Self { interpolation, stops })
    }

    pub fn stops(&self) -> &[Stop] {
        &self.stops
    }

    pub fn interpolation(&self) -> Interpolation {
        self.interpolation
    }

    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > Self::MAX_BYTES {
            return Err("Gradient exceeds 4 KiB.".into());
        }
        let file: File = serde_json::from_slice(bytes).map_err(|e| format!("Invalid gradient. {e}"))?;
        if file.schema != Self::SCHEMA {
            return Err("Choose a craft.gradient.1 file.".into());
        }
        Self::new(file.interpolation, file.stops)
    }

    pub fn source(&self) -> Result<Vec<u8>, String> {
        let file = File { schema: Self::SCHEMA.into(), interpolation: self.interpolation, stops: self.stops.clone() };
        let bytes = serde_json::to_vec_pretty(&file).map_err(|e| e.to_string())?;
        if bytes.len() > Self::MAX_BYTES {
            return Err("Gradient exceeds 4 KiB.".into());
        }
        Ok(bytes)
    }

    /// Sample the color strip independently of any host's native tint and strength.
    pub fn sample(&self, x: f32) -> [f32; 3] {
        let x = if x.is_finite() { x.clamp(0.0, 1.0) } else { 0.0 };
        let right = self.stops.partition_point(|s| s.at < x).max(1);
        let (a, b) = (&self.stops[right - 1], &self.stops[right]);
        let t = (x - a.at) / (b.at - a.at);
        let w = match self.interpolation {
            Interpolation::Linear => t,
            Interpolation::Smooth => t * t * (3.0 - 2.0 * t),
            Interpolation::Nearest => {
                if x >= a.at + (b.at - a.at) * 0.5 {
                    1.0
                } else {
                    0.0
                }
            }
        };
        std::array::from_fn(|i| a.rgb[i] + (b.rgb[i] - a.rgb[i]) * w)
    }

    pub fn apply(&self, draft: &Draft, input: GradientInput) -> Result<Draft, String> {
        let op = draft.settings.operation();
        let blocks = draft.blocks()?;
        let next = self.blocks(op, &blocks, input)?;
        let mut base = draft.clone();
        if !motion(op) && Self::recover(op, &blocks).is_none() {
            base.variations.clear();
        }
        let result = base.with_blocks(&next)?;
        result.recipe()?.pack()?;
        Ok(result)
    }

    /// Replace an RGB program or just the tint of a path, retaining any independent shape output.
    pub fn blocks(&self, op: Reference, original: &[Block], input: GradientInput) -> Result<Vec<Block>, String> {
        if !input.supports(op) {
            return Err("Choose an RGB program, light or solid path. Spatial and detail gradients need Portrait.".into());
        }
        let (mut blocks, path) = if motion(op) {
            let (blocks, output) = path_and_shape(original, op)?;
            (blocks, Some(output))
        } else {
            (Vec::new(), None)
        };
        let t = coordinate(&mut blocks, op, input);
        let half = (self.interpolation == Interpolation::Nearest).then(|| scalar(&mut blocks, "half", 0.5));
        let mut low = scalar(&mut blocks, "at0", 0.0);
        let mut result = color(&mut blocks, 0, &self.stops[0])?;
        for (i, stop) in self.stops.iter().enumerate().skip(1) {
            let high = scalar(&mut blocks, &format!("at{i}"), stop.at);
            let next = color(&mut blocks, i, stop)?;
            let weight = match self.interpolation {
                Interpolation::Smooth => expression(&mut blocks, "ease", Op::Smooth, [low, high, t]),
                Interpolation::Linear => {
                    let offset = expression(&mut blocks, "offset", Op::Sub, [t, low, 0]);
                    let width = expression(&mut blocks, "width", Op::Sub, [high, low, 0]);
                    expression(&mut blocks, "fraction", Op::Div, [offset, width, 0])
                }
                Interpolation::Nearest => {
                    let mid = expression(&mut blocks, "mid", Op::Mix, [low, high, half.ok_or("Missing midpoint.")?]);
                    expression(&mut blocks, "side", Op::Step, [mid, t, 0])
                }
            };
            result = expression(&mut blocks, "ramp", Op::Mix, [result, next, weight]);
            low = high;
        }
        if let Some([position, shape]) = path {
            expression(&mut blocks, "result", Op::Outputs, [position, result, shape]);
        }
        if blocks.len() > Block::LIMIT {
            return Err(format!("This gradient needs {} blocks. Use fewer stops or Smooth to fit {}.", blocks.len(), Block::LIMIT));
        }
        Ok(blocks)
    }
}

fn motion(op: Reference) -> bool {
    matches!(op, Reference::Formation | Reference::Beacon)
}

fn path_and_shape(original: &[Block], op: Reference) -> Result<(Vec<Block>, [u8; 2]), String> {
    if original.is_empty() || original.len() > Block::LIMIT {
        return Err("Choose a light or solid path first. Try Pendulum or Bridge.".into());
    }
    let last = original.len() - 1;
    if original[last].op == Op::Outputs {
        let mut path = original.to_vec();
        path[last].inputs[1] = path[last].inputs[0];
        let mut kept = Block::branch(&path, last)?;
        let [position, _, shape] = kept.pop().ok_or("Missing path output.")?.inputs;
        return Ok((kept, [position, shape]));
    }
    let mut blocks = Block::branch(original, last)?;
    let position = (blocks.len() - 1) as u8;
    let mut shape = Block::new("shape", Op::Vector);
    shape.value = if op == Reference::Formation { [1.0, 0.5, 0.5] } else { [1.0; 3] };
    let shape = push(&mut blocks, shape);
    Ok((blocks, [position, shape]))
}

fn scalar(blocks: &mut Vec<Block>, name: &str, value: f32) -> u8 {
    let mut block = Block::new(name, Op::Value);
    block.value = [value; 3];
    push(blocks, block)
}

fn color(blocks: &mut Vec<Block>, index: usize, stop: &Stop) -> Result<u8, String> {
    let mut block = Block::new(format!("color{index}"), if stop.label.is_some() { Op::Color } else { Op::Vector });
    block.value = stop.rgb;
    if let Some(label) = &stop.label {
        if blocks.iter().any(|b| b.label.eq_ignore_ascii_case(label)) {
            return Err(format!("The path already uses {label}. Rename the gradient control."));
        }
        block.label.clone_from(label);
    }
    Ok(push(blocks, block))
}

fn expression(blocks: &mut Vec<Block>, name: &str, op: Op, inputs: [u8; 3]) -> u8 {
    let mut block = Block::new(name, op);
    block.inputs = inputs;
    push(blocks, block)
}

fn coordinate(blocks: &mut Vec<Block>, op: Reference, input: GradientInput) -> u8 {
    match input {
        GradientInput::Automatic => {
            let src =
                blocks.iter().position(|b| b.op == Op::Source).map(|i| i as u8).unwrap_or_else(|| push(blocks, Block::new("input", Op::Source)));
            if motion(op) {
                return src;
            }
            let mut weights = Block::new("weights", Op::Vector);
            weights.value = [0.2126, 0.7152, 0.0722];
            let weights = push(blocks, weights);
            expression(blocks, "brightness", Op::Dot, [src, weights, 0])
        }
        GradientInput::Radius | GradientInput::Detail => {
            let op = if input == GradientInput::Radius { Op::Position } else { Op::Detail };
            let source = push(blocks, Block::new("input", op));
            expression(blocks, "distance", Op::Length, [source, 0, 0])
        }
        GradientInput::Across | GradientInput::Down => {
            let pos = push(blocks, Block::new("position", Op::Position));
            let axis = if input == GradientInput::Across { Op::X } else { Op::Y };
            let v = expression(blocks, "axis", axis, [pos, 0, 0]);
            let scale = scalar(blocks, "scale", if input == GradientInput::Across { 0.5 } else { -0.5 });
            let scaled = expression(blocks, "scaled", Op::Mul, [v, scale, 0]);
            let midpoint = if input == GradientInput::Across { scale } else { scalar(blocks, "center", 0.5) };
            expression(blocks, "progress", Op::Add, [scaled, midpoint, 0])
        }
    }
}
