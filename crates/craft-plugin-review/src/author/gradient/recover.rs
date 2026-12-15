use super::{Block, Draft, Gradient, GradientInput, Interpolation, Op, Reference, Stop};

impl GradientInput {
    pub const ALL: [Self; 5] = [Self::Automatic, Self::Across, Self::Down, Self::Radius, Self::Detail];
}

fn stop(block: &Block, at: f32) -> Option<Stop> {
    let label = match block.op {
        Op::Color => Some(block.label.clone()),
        Op::Vector | Op::Value => None,
        _ => return None,
    };
    Some(Stop { at, rgb: block.value, label })
}

fn same_block(a: &Block, b: &Block) -> bool {
    let same_kind = a.op == b.op || (a.op == Op::Value && b.op == Op::Vector && a.value == [a.value[0]; 3]);
    same_kind && a.inputs == b.inputs && a.value == b.value && a.label == b.label
}

impl Gradient {
    /// Read back an unmodified gradient after lowering or package fork. Variable names are cosmetic.
    pub fn recover(op: Reference, blocks: &[Block]) -> Option<(Self, GradientInput)> {
        if blocks.is_empty() || blocks.len() > Block::LIMIT {
            return None;
        }
        let get = |index: u8| blocks.get(usize::from(index));
        let mut result = blocks.last()?;
        if result.op == Op::Outputs {
            result = get(result.inputs[1])?;
        }
        let mut stops = Vec::new();
        let mut mode = None;
        while result.op == Op::Mix {
            if stops.len() >= Self::MAX_STOPS - 1 {
                return None;
            }
            let [prior, color, factor] = result.inputs;
            let weight = get(factor)?;
            let (interpolation, high) = match weight.op {
                Op::Smooth => (Interpolation::Smooth, weight.inputs[1]),
                Op::Div => (Interpolation::Linear, get(weight.inputs[1])?.inputs[0]),
                Op::Step => (Interpolation::Nearest, get(weight.inputs[0])?.inputs[1]),
                _ => return None,
            };
            mode = Some(interpolation);
            stops.push(stop(get(color)?, get(high)?.value[0])?);
            result = get(prior)?;
        }
        stops.push(stop(result, 0.0)?);
        stops.reverse();
        let gradient = Self::new(mode?, stops).ok()?;
        for input in GradientInput::ALL {
            if let Ok(expected) = gradient.blocks(op, blocks, input)
                && expected.len() == blocks.len()
                && blocks.iter().zip(&expected).all(|(a, b)| same_block(a, b))
            {
                return Some((gradient, input));
            }
        }
        None
    }
}

impl Draft {
    /// Extract reusable stops and the coordinate used in this draft.
    pub fn gradient(&self) -> Result<(Gradient, GradientInput), String> {
        Gradient::recover(self.settings.operation(), &self.blocks()?).ok_or_else(|| "Choose a program made with the gradient editor.".to_owned())
    }
}
