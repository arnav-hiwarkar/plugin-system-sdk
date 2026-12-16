use super::{
    Draft, Reference,
    blocks::{Block, Op},
    combine::push,
};
use crate::Variation;

/// Interpolate two sets of control values inside a single program.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Transition {
    #[default]
    Slider,
    Linear,
    Smooth,
}

fn slider(blocks: &mut Vec<Block>, name: &str, label: &str, value: f32) -> u8 {
    let mut block = Block::new(name, Op::Slider);
    block.label = label.into();
    block.value[0] = value;
    push(blocks, block)
}

impl Transition {
    pub fn input(operation: Reference) -> &'static str {
        match operation {
            Reference::Timing => "selection order",
            Reference::Formation => "object order",
            Reference::Beacon | Reference::Drift | Reference::Motion => "layer time",
            Reference::Dialogue | Reference::Pulse => "clip time",
            Reference::Grade | Reference::Portrait | Reference::Mend => "source brightness",
        }
    }

    fn driver(self, blocks: &mut Vec<Block>, operation: Reference) -> (u8, Option<u8>) {
        if self == Self::Slider {
            return (slider(blocks, "transition", "Transition", 0.5), None);
        }
        let source = push(blocks, Block::new("input", Op::Source));
        let input = match operation {
            Reference::Timing | Reference::Formation | Reference::Beacon | Reference::Drift => source,
            Reference::Motion | Reference::Pulse | Reference::Dialogue => {
                let mut z = Block::new("progress", Op::Z);
                z.inputs[0] = source;
                push(blocks, z)
            }
            Reference::Grade | Reference::Portrait | Reference::Mend => {
                let mut weights = Block::new("weights", Op::Vector);
                weights.value = [0.2126, 0.7152, 0.0722];
                let mut dot = Block::new("brightness", Op::Dot);
                dot.inputs = [source, push(blocks, weights), 0];
                push(blocks, dot)
            }
        };
        let amount = if self == Self::Smooth {
            let mut smooth = Block::new("transition", Op::Smooth);
            smooth.inputs = [slider(blocks, "start", "Transition start", 0.0), slider(blocks, "end", "Transition end", 1.0), input];
            push(blocks, smooth)
        } else {
            input
        };
        (amount, Some(source))
    }
}

fn endpoint(block: &Block, choice: &Variation) -> Result<[f32; 3], String> {
    let label = &block.label;
    match block.op {
        Op::Slider => choice.sliders.get(label).map(|v| [*v; 3]),
        Op::Color => choice.colors.get(label).copied(),
        _ => None,
    }
    .ok_or_else(|| format!("Missing control {label} in {}.", choice.name))
}

impl Draft {
    /// Compile two saved choices to editable constants and Mix nodes. Shared controls stay live.
    /// The operation, resources and identity stay fixed. No runtime state or second pass is needed.
    pub fn transition(&self, from: &str, to: &str, mode: Transition) -> Result<Self, String> {
        let original = self.blocks()?;
        let lookup = |name: &str| self.variations.iter().find(|v| v.name == name).ok_or_else(|| format!("No variation named {name:?}."));
        let (a, b) = (lookup(from)?, lookup(to)?);
        let active = Block::dependencies(&original, original.len().saturating_sub(1))?;
        let mut blocks = Vec::with_capacity(Block::LIMIT);
        let (amount, source) = mode.driver(&mut blocks, self.settings.operation());
        let mut remap = [0u8; Block::LIMIT];
        let mut changed = false;
        let mut switch = None;
        for (i, mut block) in original.into_iter().enumerate() {
            if active & (1u128 << i) == 0 {
                continue;
            }
            if let (Op::Source, Some(source)) = (block.op, source) {
                remap[i] = source;
                continue;
            }
            for slot in &mut block.inputs[..block.op.ports().len()] {
                *slot = remap[usize::from(*slot)];
            }
            if matches!(block.op, Op::Slider | Op::Color) {
                let ends = [endpoint(&block, a)?, endpoint(&block, b)?];
                if ends[0] == ends[1] {
                    if block.op == Op::Slider {
                        block.value[0] = ends[0][0];
                    } else {
                        block.value = ends[0];
                    }
                } else {
                    changed = true;
                    let kind = if block.op == Op::Slider { Op::Value } else { Op::Vector };
                    let [start, end] = [0, 1].map(|side| {
                        let mut point = Block::new(format!("{}{}", if side == 0 { "from" } else { "to" }, i), kind);
                        point.value = ends[side];
                        push(&mut blocks, point)
                    });
                    let blend = if block.kind.is_continuous() {
                        amount
                    } else {
                        *switch.get_or_insert_with(|| {
                            let mut half = Block::new("half", Op::Value);
                            half.value = [0.5; 3];
                            let mut step = Block::new("switch", Op::Step);
                            step.inputs = [push(&mut blocks, half), amount, 0];
                            push(&mut blocks, step)
                        })
                    };
                    block = Block::new(block.name, Op::Mix);
                    block.inputs = [start, end, blend];
                }
            }
            remap[i] = push(&mut blocks, block);
        }
        if !changed {
            return Err("Choose variations that differ on a control used by the output.".into());
        }
        if blocks.len() > Block::LIMIT {
            return Err(format!("Transition needs {} blocks. Simplify the source to fit {}.", blocks.len(), Block::LIMIT));
        }
        let mut base = self.clone();
        base.variations.clear();
        let draft = base.with_blocks(&blocks)?;
        draft.recipe()?.pack()?;
        Ok(draft)
    }
}
