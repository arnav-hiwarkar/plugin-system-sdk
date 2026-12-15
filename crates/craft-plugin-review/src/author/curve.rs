use super::{
    Draft, Reference,
    blocks::{Block, Op},
};

/// A cubic Bézier path or palette compiled entirely into ordinary, editable Mix blocks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cubic {
    pub points: [[f32; 3]; 4],
}

impl Cubic {
    pub fn starter(operation: Reference) -> Option<Self> {
        let points = match operation {
            Reference::Formation | Reference::Beacon => [[0.08, 0.75, 0.25], [0.28, 0.02, 1.0], [0.64, 0.15, 0.9], [0.93, 0.68, 0.55]],
            Reference::Drift => [[0.0, 0.2, 0.0], [0.75, 0.8, 1.0], [0.88, 1.0, 1.0], [1.0, 0.4, 0.2]],
            Reference::Grade | Reference::Portrait | Reference::Mend => {
                [[0.05, 0.08, 0.18], [0.19, 0.33, 0.52], [0.94, 0.52, 0.24], [1.0, 0.96, 0.75]]
            }
            _ => return None,
        };
        Some(Self { points })
    }

    pub fn palette(operation: Reference) -> bool {
        matches!(operation, Reference::Grade | Reference::Portrait | Reference::Mend)
    }

    pub fn sample(self, t: f32) -> [f32; 3] {
        let mut p = self.points;
        let t = t.clamp(0.0, 1.0);
        for count in (1..=3).rev() {
            for i in 0..count {
                p[i] = std::array::from_fn(|j| p[i][j] + (p[i + 1][j] - p[i][j]) * t);
            }
        }
        p[0]
    }

    pub fn blocks(self, operation: Reference) -> Result<Vec<Block>, String> {
        if Self::starter(operation).is_none() {
            return Err("Choose a path, particle or color operation.".into());
        }
        if !self.points.as_flattened().iter().all(|p| (0.0..=1.0).contains(p)) {
            return Err("Keep every cubic control point in the unit cube.".into());
        }
        let palette = Self::palette(operation);
        let mut blocks = vec![Block::new("input", Op::Source)];
        let t = if palette {
            let mut weights = Block::new("weights", Op::Vector);
            weights.value = [0.2126, 0.7152, 0.0722];
            let mut brightness = Block::new("luma", Op::Dot);
            brightness.inputs = [0, 1, 0];
            blocks.extend([weights, brightness]);
            2
        } else {
            0
        };
        let mut first = blocks.len() as u8;
        for (i, value) in self.points.into_iter().enumerate() {
            let mut point = Block::new(format!("point{i}"), if palette { Op::Color } else { Op::Vector });
            point.value = value;
            if palette {
                point.label = ["Shadows", "Low mids", "High mids", "Highlights"][i].into();
            }
            blocks.push(point);
        }
        for count in (1..=3).rev() {
            let next = blocks.len() as u8;
            for i in 0..count {
                let mut block = Block::new(format!("mix{count}_{i}"), Op::Mix);
                block.inputs = [first + i, first + i + 1, t];
                blocks.push(block);
            }
            first = next;
        }
        Ok(blocks)
    }

    /// Recognize a lowered path after a package fork without relying on author variable names.
    pub fn from_blocks(operation: Reference, blocks: &[Block]) -> Option<Self> {
        let first = if Self::palette(operation) { 3 } else { 1 };
        let points = blocks.get(first..first + 4)?;
        let curve = Self { points: std::array::from_fn(|i| points[i].value) };
        let expected = curve.blocks(operation).ok()?;
        if expected.len() != blocks.len() {
            return None;
        }
        for (actual, pattern) in blocks.iter().zip(expected) {
            let same_kind = pattern.op == actual.op || (actual.op == Op::Value && pattern.op == Op::Vector && actual.value == [actual.value[0]; 3]);
            if !same_kind || actual.label != pattern.label || actual.value != pattern.value || actual.inputs != pattern.inputs {
                return None;
            }
        }
        Some(curve)
    }

    /// Make a new draft with this curve in place of its old program. Settings and brushes stay.
    pub fn apply(self, draft: &Draft) -> Result<Draft, String> {
        draft.with_blocks(&self.blocks(draft.settings.operation())?)
    }
}
