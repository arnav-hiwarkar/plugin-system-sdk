use crate::{Block, Draft, Op, Program, Settings, recipe::Recipe, reference::Reference};
use serde::{Deserialize, Serialize};

/// Portable, equally spaced XYZ samples over a closed unit interval. The authoring
/// tool lowers them to ordinary field blocks. Editors never parse a samples file.
#[derive(Clone, Debug, PartialEq)]
pub struct SampledCurve(Vec<[f32; 3]>);

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Input {
    schema: String,
    values: Vec<[f32; 3]>,
}

impl SampledCurve {
    pub const MAX_BYTES: usize = 4096;
    pub const MAX_POINTS: usize = 17;

    pub fn new(values: Vec<[f32; 3]>) -> Result<Self, String> {
        if !(2..=Self::MAX_POINTS).contains(&values.len()) || values.iter().flatten().any(|v| !(0.0..=1.0).contains(v)) {
            return Err("Use 2 to 17 equally spaced triples of finite values from zero to one.".into());
        }
        Ok(Self(values))
    }

    pub fn read(source: &[u8]) -> Result<Self, String> {
        if source.len() > Self::MAX_BYTES {
            return Err("A sample curve must fit in 4096 bytes.".into());
        }
        let input: Input = serde_json::from_slice(source).map_err(|e| format!("Invalid sample curve. {e}"))?;
        if input.schema != "craft.samples.1" {
            return Err("Choose a craft.samples.1 curve.".into());
        }
        Self::new(input.values)
    }

    pub fn source(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec(&Input { schema: "craft.samples.1".into(), values: self.0.clone() }).map_err(|e| e.to_string())
    }

    pub fn values(&self) -> &[[f32; 3]] {
        &self.0
    }

    /// Sample the neutral diagonal of an SDR cube. This is a one-dimensional
    /// path, distinct from applying the complete three-dimensional color table.
    pub fn from_cube(bytes: &[u8]) -> Result<Self, String> {
        Self::new(crate::read_cube(bytes)?.diagonal().to_vec())
    }

    /// Build a new editable draft, keeping the destination's own input contract.
    /// Numeric control values blend the curve with the destination's neutral
    /// output and shift evaluation along the horizontal axis.
    pub fn draft(&self, id: &str, operation: Reference) -> Result<Draft, String> {
        use Reference::*;
        let settings = match operation {
            Grade => Settings::Grade { contrast: 1.0, saturation: 1.0, strength: 1.0 },
            Portrait => Settings::Portrait { radius: 1, detail_gain: 1.0, tone_gain: 1.0 },
            _ => operation.defaults(),
        };
        Draft::from(Recipe::new(id, [1, 0, 0], settings)?).with_blocks(&self.blocks(operation, 0.0, 1.0)?)
    }

    /// Change the number of points, linearly interpolating the existing shape.
    pub fn resampled(&self, count: usize) -> Result<Self, String> {
        if !(2..=Self::MAX_POINTS).contains(&count) {
            return Err("Choose 2 to 17 samples.".into());
        }
        let last = self.0.len() - 1;
        let points = (0..count)
            .map(|i| {
                let numerator = i * last;
                let left = numerator / (count - 1);
                let remainder = numerator % (count - 1);
                if remainder == 0 {
                    return self.0[left];
                }
                let t = remainder as f32 / (count - 1) as f32;
                std::array::from_fn(|c| {
                    let a = self.0[left][c];
                    (a + (self.0[left + 1][c] - a) * t).clamp(0.0, 1.0)
                })
            })
            .collect();
        Self::new(points)
    }

    /// Recognize the complete lowered graph, including slider ranges and input
    /// wiring. Variable names and scalar spellings of equal triples may differ.
    pub fn from_blocks(operation: Reference, blocks: &[Block]) -> Option<(Self, f32, f32)> {
        if blocks.len() > Block::LIMIT || blocks.last()?.op != Op::Mix {
            return None;
        }
        let mut points = Vec::new();
        for b in blocks[..blocks.len() - 1].iter().filter(|b| b.op == Op::Mix) {
            if points.is_empty() {
                points.push(blocks.get(usize::from(b.inputs[0]))?.value);
            }
            points.push(blocks.get(usize::from(b.inputs[1]))?.value);
        }
        let curve = Self::new(points).ok()?;
        let mut controls = blocks.iter().filter(|b| b.op == Op::Slider);
        let shift = controls.next()?.value[0];
        let amount = controls.next()?.value[0];
        let pattern = curve.blocks(operation, shift, amount).ok()?;
        if pattern.len() != blocks.len() {
            return None;
        }
        for (b, mut expected) in blocks.iter().zip(pattern) {
            if b.op == Op::Value && expected.op == Op::Vector && b.value == [b.value[0]; 3] {
                expected.op = Op::Value;
            }
            expected.name.clone_from(&b.name);
            if b != &expected {
                return None;
            }
        }
        Some((curve, shift, amount))
    }

    /// Emit bounded program blocks for an existing operation and control defaults.
    pub fn blocks(&self, operation: Reference, shift: f32, amount: f32) -> Result<Vec<Block>, String> {
        use Reference::*;
        Program::build(|p| {
            let input = p.apply(Op::Source, [])?;
            let coordinate = match operation {
                Motion | Timing => p.apply(Op::X, [input])?,
                Dialogue | Pulse => p.apply(Op::Z, [input])?,
                Grade | Mend | Portrait => {
                    let weights = p.vector([0.2126, 0.7152, 0.0722])?;
                    p.apply(Op::Dot, [input, weights])?
                }
                Formation | Beacon | Drift => input,
            };
            let shift = p.slider("Curve shift", shift, -1.0..=1.0)?;
            let at = p.apply(Op::Add, [coordinate, shift])?;
            let scale = p.scalar((self.0.len() - 1) as f32)?;
            let mut segment = p.apply(Op::Mul, [at, scale])?;
            let one = p.scalar(1.0)?;
            let mut output = p.vector(self.0[0])?;
            for (i, &sample) in self.0.iter().enumerate().skip(1) {
                if i > 1 {
                    segment = p.apply(Op::Sub, [segment, one])?;
                }
                let point = p.vector(sample)?;
                output = p.apply(Op::Mix, [output, point, segment])?;
            }
            let neutral = match operation {
                Motion | Timing => coordinate,
                Grade | Mend | Portrait => input,
                Dialogue | Pulse => one,
                Beacon => p.vector([0.5, 0.5, 1.0])?,
                Drift => p.apply(Op::Join, [coordinate, one, one])?,
                Formation => {
                    let center = p.scalar(0.5)?;
                    p.apply(Op::Join, [coordinate, center, center])?
                }
            };
            let amount = p.slider("Curve amount", amount, 0.0..=1.0)?;
            p.apply(Op::Mix, [neutral, output, amount])
        })
    }
}
