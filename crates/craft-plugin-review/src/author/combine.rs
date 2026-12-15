use super::{
    Draft, Reference,
    blocks::{Block, Op},
};

/// How another program feeds the destination. Only its math and exposed controls are imported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Combine {
    Replace,
    Then,
    Blend,
}

impl Combine {
    /// RGB triples and normalized path samples can each move within their family.
    pub fn supports(self, target: Reference, donor: Reference) -> bool {
        use Reference::*;
        let rgb = |op| matches!(op, Portrait | Grade | Mend);
        let motion = |op| matches!(op, Formation | Beacon | Drift);
        (rgb(target) && rgb(donor)) || (self != Self::Then && (target == donor || (motion(target) && motion(donor))))
    }
}

fn unique(text: &str, limit: usize, used: impl Fn(&str) -> bool) -> String {
    let mut value = text.to_string();
    let mut suffix = 2;
    while used(&value) {
        let tail = format!("_{suffix}");
        value = text.chars().take(limit - tail.len()).collect();
        value.push_str(&tail);
        suffix += 1;
    }
    value
}

fn push(blocks: &mut Vec<Block>, mut block: Block) -> u8 {
    block.name = unique(&block.name, 32, |name| blocks.iter().any(|b| b.name == name));
    if !block.label.is_empty() {
        block.label = unique(&block.label, 32, |label| blocks.iter().any(|b| b.label.eq_ignore_ascii_case(label)));
    }
    let index = blocks.len() as u8;
    blocks.push(block);
    index
}

fn normalized(blocks: &mut Vec<Block>, index: u8, bounds: &mut Option<[u8; 2]>) -> u8 {
    if matches!(blocks[usize::from(index)].op, Op::Source | Op::Color | Op::Step | Op::Smooth | Op::Fract | Op::Hash) {
        return index;
    }
    let [low, high] = *bounds.get_or_insert_with(|| {
        [0.0, 1.0].map(|v| {
            let mut bound = Block::new(if v == 0.0 { "zero" } else { "one" }, Op::Value);
            bound.value = [v; 3];
            push(blocks, bound)
        })
    });
    let mut clamp = Block::new("normalized", Op::Mix);
    clamp.inputs = [low, high, index];
    push(blocks, clamp)
}

fn uses_source(blocks: &[Block]) -> bool {
    let mut reads = [false; Block::LIMIT];
    for (i, block) in blocks.iter().enumerate() {
        reads[i] = block.op == Op::Source || block.inputs[..block.op.ports().len()].iter().any(|&slot| reads[usize::from(slot)]);
    }
    !blocks.is_empty() && reads[blocks.len() - 1]
}

impl Draft {
    /// Import from a canonical Craft recipe package or an editable JSON source. No reference or grant is retained.
    pub fn combine_bytes(&self, data: &[u8], mode: Combine) -> Result<Self, String> {
        let donor = if data.starts_with(b"PK") {
            let crate::ReviewedPackage::Recipe { recipe, .. } = crate::ReviewedPackage::read(data)? else {
                return Err("Choose a recipe package with a field program.".into());
            };
            Self::from(*recipe)
        } else {
            Self::read(data)?
        };
        self.combine(&donor, mode)
    }

    /// Assemble one editable, bounded program under the current identity, resources and native settings.
    pub fn combine(&self, donor: &Draft, mode: Combine) -> Result<Self, String> {
        let target = self.settings.operation();
        if !mode.supports(target, donor.settings.operation()) {
            return Err("Choose compatible input channels. Only RGB programs can run in sequence.".into());
        }
        let other = donor.blocks()?;
        if other.is_empty() {
            return Err("Choose a source with a custom program.".into());
        }
        let mut blocks = if mode == Combine::Replace { Vec::new() } else { self.blocks()? };
        if mode != Combine::Replace && blocks.is_empty() {
            return Err("Use Replace to import the first program.".into());
        }
        if mode == Combine::Then && !uses_source(&other) {
            return Err("The next program must use its source in the final output.".into());
        }
        let mut bounds = None;
        let first = blocks.len().saturating_sub(1) as u8;
        let mut input = match mode {
            Combine::Then => Some(normalized(&mut blocks, first, &mut bounds)),
            Combine::Blend => blocks.iter().position(|b| b.op == Op::Source).map(|i| i as u8),
            Combine::Replace => None,
        };
        let mut remap = [0u8; Block::LIMIT];
        let mut last = 0;
        for (i, mut block) in other.into_iter().enumerate() {
            for slot in &mut block.inputs[..block.op.ports().len()] {
                *slot = remap[usize::from(*slot)];
            }
            last = if block.op == Op::Source { *input.get_or_insert_with(|| push(&mut blocks, block)) } else { push(&mut blocks, block) };
            remap[i] = last;
        }
        if mode == Combine::Blend {
            let a = normalized(&mut blocks, first, &mut bounds);
            let b = normalized(&mut blocks, last, &mut bounds);
            let mut amount = Block::new("blend", Op::Slider);
            amount.label = "Program blend".into();
            let mut mix = Block::new("combined", Op::Mix);
            mix.inputs = [a, b, push(&mut blocks, amount)];
            push(&mut blocks, mix);
        } else if usize::from(last) + 1 != blocks.len() {
            return Err("The imported output only repeats the source. Choose a different program.".into());
        }
        if blocks.len() > Block::LIMIT {
            return Err(format!("Combined program needs {} blocks. Simplify it to fit {}.", blocks.len(), Block::LIMIT));
        }
        let combined = self.with_blocks(&blocks)?;
        combined.recipe()?.pack()?;
        Ok(combined)
    }
}
