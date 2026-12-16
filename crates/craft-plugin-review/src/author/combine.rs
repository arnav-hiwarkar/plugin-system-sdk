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
    Appearance,
}

impl Combine {
    /// RGB triples and normalized path samples can each move within their family.
    pub fn supports(self, target: Reference, donor: Reference) -> bool {
        use Reference::*;
        if self == Self::Appearance {
            return target == donor && matches!(target, Formation | Beacon | Pulse);
        }
        let rgb = |op| matches!(op, Portrait | Grade | Mend);
        let motion = |op| matches!(op, Formation | Beacon | Drift | Motion);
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

pub(super) fn reserve_points(existing: &[Block], incoming: &mut [Block]) {
    let unit = |b: &Block| b.op == Op::Slider && b.kind.is_continuous() && b.value[1..] == [0.0, 1.0];
    for x in 0..incoming.len() {
        if !unit(&incoming[x]) {
            continue;
        }
        let Some(stem) = incoming[x].label.strip_suffix(" X") else {
            continue;
        };
        let Some(y) = incoming.iter().position(|b| unit(b) && b.label.strip_suffix(" Y") == Some(stem)) else {
            continue;
        };
        let name = unique(stem, 30, |candidate| {
            let conflict = |b: &Block| {
                b.label
                    .rsplit_once(' ')
                    .is_some_and(|(v, axis)| (axis.eq_ignore_ascii_case("X") || axis.eq_ignore_ascii_case("Y")) && v.eq_ignore_ascii_case(candidate))
            };
            existing.iter().any(conflict) || incoming.iter().enumerate().any(|(i, b)| i != x && i != y && conflict(b))
        });
        incoming[x].label = format!("{name} X");
        incoming[y].label = format!("{name} Y");
    }
}

pub(super) fn push(blocks: &mut Vec<Block>, mut block: Block) -> u8 {
    block.name = unique(&block.name, 32, |name| blocks.iter().any(|b| b.name == name));
    if !block.label.is_empty() {
        block.label = unique(&block.label, 32, |label| blocks.iter().any(|b| b.label.eq_ignore_ascii_case(label)));
    }
    let index = blocks.len() as u8;
    blocks.push(block);
    index
}

fn normalized(blocks: &mut Vec<Block>, index: u8, bounds: &mut Option<[u8; 2]>) -> u8 {
    if matches!(blocks[usize::from(index)].op, Op::Source | Op::Color | Op::Step | Op::Smooth | Op::Fract | Op::Hash | Op::Noise | Op::Diffuse) {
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

impl Draft {
    /// Rotate the position output of a Formation about its vertical center line.
    /// Original appearance branches remain independent. The angle is editable in radians.
    pub fn with_orbit(&self) -> Result<Self, String> {
        if self.settings.operation() != Reference::Formation {
            return Err("Choose a Formation path to animate.".into());
        }
        let mut blocks = self.blocks()?;
        if blocks.is_empty() || blocks.len() + 8 > Block::LIMIT {
            return Err("Start with a path and leave eight free blocks for its orbit.".into());
        }
        if blocks.iter().any(|b| b.op == Op::Time) {
            return Err("This path already uses time. Edit its motion blocks.".into());
        }
        let output = if blocks.last().is_some_and(|b| b.op == Op::Outputs) { blocks.pop() } else { None };
        let path = output.as_ref().map_or((blocks.len() - 1) as u8, |b| b.inputs[0]);
        let mut center = Block::new("pivot", Op::Value);
        center.value = [0.5; 3];
        let center = push(&mut blocks, center);
        let mut local = Block::new("localPoint", Op::Sub);
        local.inputs = [path, center, 0];
        let local = push(&mut blocks, local);
        let mut axis = Block::new("up", Op::Vector);
        axis.value = [0.0, 1.0, 0.0];
        let axis = push(&mut blocks, axis);
        let time = push(&mut blocks, Block::new("elapsed", Op::Time));
        let mut sweep = Block::new("sweep", Op::Value);
        let turn = std::f32::consts::TAU;
        sweep.value = [turn; 3];
        if blocks.iter().filter(|b| matches!(b.op, Op::Color | Op::Slider)).count() < 32 {
            sweep.op = Op::Slider;
            sweep.label = "Orbit radians".into();
            sweep.value = [turn, -2.0 * turn, 2.0 * turn];
        }
        let sweep = push(&mut blocks, sweep);
        let mut angle = Block::new("rotation", Op::Mul);
        angle.inputs = [time, sweep, 0];
        let angle = push(&mut blocks, angle);
        let mut spin = Block::new("turned", Op::Spin);
        spin.inputs = [local, axis, angle];
        let spin = push(&mut blocks, spin);
        let mut world = Block::new("moving", Op::Add);
        world.inputs = [spin, center, 0];
        let world = push(&mut blocks, world);
        if let Some(mut output) = output {
            output.inputs[0] = world;
            push(&mut blocks, output);
        }
        self.with_blocks(&blocks)
    }

    /// Preserve a camera voting rule and give the artist control over a separate Volume proposal.
    /// Constant blocks replace controls that would exceed the package control budget.
    pub fn with_ducking(&self) -> Result<Self, String> {
        if self.settings.operation() != Reference::Dialogue {
            return Err("Choose a Dialogue package.".into());
        }
        let mut blocks = self.blocks()?;
        if blocks.last().is_some_and(|b| b.op == Op::Outputs) {
            return Err("This package already defines Volume outputs.".into());
        }
        if blocks.len() + 9 > Block::LIMIT {
            return Err("Free nine blocks to add Volume outputs.".into());
        }
        let mut one = Block::new("unity", Op::Value);
        one.value = [1.0; 3];
        let votes = blocks.len().saturating_sub(1) as u8;
        let unity = push(&mut blocks, one);
        let mut available = 32usize.saturating_sub(blocks.iter().filter(|b| matches!(b.op, Op::Slider | Op::Color)).count());
        let mut amount = |name: &str, label: &str, default: f32| {
            let mut b = Block::new(name, Op::Value);
            b.value = [default; 3];
            if available > 0 {
                available -= 1;
                b.op = Op::Slider;
                b.label = label.to_owned();
                b.value = [default, 0.0, 1.0];
            }
            push(&mut blocks, b)
        };
        let shape = [amount("depth", "Music depth", 0.8), amount("attack", "Attack", 0.1), amount("release", "Release", 0.45)];
        let mix = [amount("weightA", "Mic A weight", 1.0), amount("weightB", "Mic B weight", 1.0), unity];
        let mut mics = Block::new("mics", Op::Join);
        mics.inputs = mix;
        let mut fade = Block::new("fade", Op::Join);
        fade.inputs = shape;
        let mut result = Block::new("result", Op::Outputs);
        result.inputs = [votes, push(&mut blocks, mics), push(&mut blocks, fade)];
        push(&mut blocks, result);
        self.with_blocks(&blocks)
    }

    /// Keep the primary output and append two neutral outputs for the selected adapter.
    pub fn with_appearance(&self) -> Result<Self, String> {
        let mut blocks = self.blocks()?;
        let Some(path) = blocks.last() else { return Err("Start with a path or exposure program.".into()) };
        if path.op == Op::Outputs {
            return Err("This program already has appearance outputs.".into());
        }
        let shape = match self.settings.operation() {
            Reference::Formation => [1.0, 0.5, 0.5],
            Reference::Beacon => [1.0; 3],
            Reference::Pulse => [0.5; 3],
            _ => return Err("Choose a Formation, Beacon or Pulse program.".into()),
        };
        let first = (blocks.len() - 1) as u8;
        let pulse = self.settings.operation() == Reference::Pulse;
        let mut color = Block::new(if pulse { "balance" } else { "tint" }, Op::Value);
        if !pulse
            && blocks.iter().filter(|b| b.op == Op::Color).count() < 8
            && blocks.iter().filter(|b| matches!(b.op, Op::Color | Op::Slider)).count() < 32
        {
            color.op = Op::Color;
            color.label = "Tint multiplier".into();
        }
        color.value = if pulse { [0.5; 3] } else { [1.0; 3] };
        let mut style = Block::new(if pulse { "tone" } else { "shape" }, Op::Vector);
        style.value = shape;
        let mut output = Block::new("result", Op::Outputs);
        output.inputs = [first, push(&mut blocks, color), push(&mut blocks, style)];
        push(&mut blocks, output);
        self.with_blocks(&blocks)
    }

    /// Import from a canonical Craft recipe package or an editable JSON source. No reference or grant is retained.
    pub fn combine_bytes(&self, data: &[u8], mode: Combine) -> Result<Self, String> {
        self.combine(&Self::donor(data)?, mode)
    }

    /// Read only validated recipe data, without importing an enablement or executable.
    pub fn donor(data: &[u8]) -> Result<Self, String> {
        if data.starts_with(b"PK") {
            let crate::ReviewedPackage::Recipe { recipe, .. } = crate::ReviewedPackage::read(data)? else {
                return Err("Choose an editable recipe package.".into());
            };
            Ok(Self::from(*recipe))
        } else {
            Self::read(data)
        }
    }

    /// Assemble one editable, bounded program under the current identity, resources and native settings.
    pub fn combine(&self, donor: &Draft, mode: Combine) -> Result<Self, String> {
        let target = self.settings.operation();
        if !mode.supports(target, donor.settings.operation()) {
            return Err("Choose compatible input channels. Only RGB programs can run in sequence.".into());
        }
        let mut other = donor.blocks()?;
        if other.is_empty() {
            return Err("Choose a source with a custom program.".into());
        }
        let mut blocks = if mode == Combine::Replace { Vec::new() } else { self.blocks()? };
        if mode != Combine::Replace && blocks.is_empty() {
            return Err("Use Replace to import the first program.".into());
        }
        reserve_points(&blocks, &mut other);
        let donor_outputs = other.last().filter(|b| b.op == Op::Outputs);
        let base_outputs = blocks.last().filter(|b| b.op == Op::Outputs);
        if mode == Combine::Blend && (base_outputs.is_some() || donor_outputs.is_some()) {
            return Err("Extract a single branch to blend, or copy just the appearance.".into());
        }
        if donor_outputs.is_some() && target != donor.settings.operation() {
            return Err("Shape channels differ across operations. Extract a single path to reuse it here.".into());
        }
        let mut keep = u128::MAX;
        if mode == Combine::Appearance {
            let output = donor_outputs.ok_or("Choose a program ending in outputs path tint shape.")?;
            let path = base_outputs.map_or(blocks.len() - 1, |b| usize::from(b.inputs[0]));
            blocks = Block::branch(&blocks, path)?;
            let [_, tint, shape] = output.inputs;
            keep = Block::dependencies(&other, usize::from(tint))? | Block::dependencies(&other, usize::from(shape))? | (1u128 << (other.len() - 1));
        }
        if mode == Combine::Then {
            let live = Block::dependencies(&other, other.len() - 1)?;
            if !other.iter().enumerate().any(|(i, b)| live & (1u128 << i) != 0 && b.op == Op::Source) {
                return Err("The next program must use its source in the final output.".into());
            }
        }
        let mut bounds = None;
        let first = blocks.len().saturating_sub(1) as u8;
        let mut input = match mode {
            Combine::Then => Some(normalized(&mut blocks, first, &mut bounds)),
            Combine::Blend | Combine::Appearance => blocks.iter().position(|b| b.op == Op::Source).map(|i| i as u8),
            Combine::Replace => None,
        };
        let mut remap = [0u8; Block::LIMIT];
        let mut last = 0;
        for (i, mut block) in other.into_iter().enumerate() {
            if keep & (1u128 << i) == 0 {
                continue;
            }
            for (port, slot) in block.inputs[..block.op.ports().len()].iter_mut().enumerate() {
                *slot = if mode == Combine::Appearance && block.op == Op::Outputs && port == 0 { first } else { remap[usize::from(*slot)] };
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
        let combined = if mode == Combine::Replace && !self.variations.is_empty() {
            let mut base = self.clone();
            base.variations.clear();
            base.with_blocks(&blocks)?
        } else {
            self.with_blocks(&blocks)?
        };
        combined.recipe()?.pack()?;
        Ok(combined)
    }
}

impl Draft {
    /// Limit a Portrait program to a feathered oval. The kit emits editable ordinary expressions.
    pub fn with_focus(&self) -> Result<Self, String> {
        if self.settings.operation() != Reference::Portrait {
            return Err("Choose a Portrait program for a focus point.".into());
        }
        let mut blocks = self.blocks()?;
        if blocks.iter().filter(|b| matches!(b.op, Op::Slider | Op::Color)).count() > 28 {
            return Err("Free four control slots for a point, radius and feather.".into());
        }
        let center = unique("Focus", 28, |label| {
            blocks.iter().any(|b| [" X", " Y"].iter().any(|suffix| b.label.eq_ignore_ascii_case(&format!("{label}{suffix}"))))
        });
        let adjusted = if blocks.is_empty() { push(&mut blocks, Block::new("adjusted", Op::Source)) } else { (blocks.len() - 1) as u8 };
        let get = |blocks: &mut Vec<Block>, op: Op, name: &str| {
            if let Some(i) = blocks.iter().position(|b| b.op == op) { i as u8 } else { push(blocks, Block::new(name, op)) }
        };
        let mut bounds = None;
        let adjusted = normalized(&mut blocks, adjusted, &mut bounds);
        let original = get(&mut blocks, Op::Original, "original");
        let uv = get(&mut blocks, Op::Uv, "uv");
        let mut slider = |name: &str, label: String, range: [f32; 3]| {
            let mut b = Block::new(name, Op::Slider);
            b.value = range;
            b.label = label;
            push(&mut blocks, b)
        };
        let x = slider("focusX", format!("{center} X"), [0.5, 0.0, 1.0]);
        let y = slider("focusY", format!("{center} Y"), [0.5, 0.0, 1.0]);
        let radius = slider("focusRadius", "Focus radius".into(), [0.25, 0.0, 1.0]);
        let feather = slider("feather", "Feather".into(), [0.1, 0.001, 0.5]);
        let zero = bounds.map_or_else(|| push(&mut blocks, Block::new("zero", Op::Value)), |b| b[0]);
        let mut connect = |name: &str, op: Op, inputs: [u8; 3]| {
            let mut b = Block::new(name, op);
            b.inputs = inputs;
            push(&mut blocks, b)
        };
        let center = connect("point", Op::Join, [x, y, zero]);
        let distance = connect("distance", Op::Distance, [uv, center, 0]);
        let outer = connect("outer", Op::Add, [radius, feather, 0]);
        let outside = connect("outside", Op::Smooth, [radius, outer, distance]);
        connect("focused", Op::Mix, [adjusted, original, outside]);
        if blocks.len() > Block::LIMIT {
            return Err(format!("The focused program needs {} blocks. Compact it first or simplify the effect.", blocks.len()));
        }
        let next = self.with_blocks(&blocks)?;
        next.recipe()?.pack()?;
        Ok(next)
    }
}
