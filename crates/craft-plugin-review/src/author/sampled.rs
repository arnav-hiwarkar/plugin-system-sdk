use crate::{Draft, Op, Settings, reference::Reference};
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
        Draft::build_program(id, [1, 0, 0], settings, |p| {
            let input = p.apply(Op::Source, [])?;
            let coordinate = match operation {
                Motion => p.apply(Op::X, [input])?,
                Dialogue | Pulse => p.apply(Op::Z, [input])?,
                Grade | Mend | Portrait => {
                    let weights = p.vector([0.2126, 0.7152, 0.0722])?;
                    p.apply(Op::Dot, [input, weights])?
                }
                Formation | Beacon | Drift => input,
            };
            let shift = p.slider("Curve shift", 0.0, -1.0..=1.0)?;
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
                Motion => coordinate,
                Grade | Mend | Portrait => input,
                Dialogue | Pulse => one,
                Beacon => p.vector([0.5, 0.5, 1.0])?,
                Drift => p.apply(Op::Join, [coordinate, one, one])?,
                Formation => {
                    let center = p.scalar(0.5)?;
                    p.apply(Op::Join, [coordinate, center, center])?
                }
            };
            let amount = p.slider("Curve amount", 1.0, 0.0..=1.0)?;
            p.apply(Op::Mix, [neutral, output, amount])
        })
    }
}
