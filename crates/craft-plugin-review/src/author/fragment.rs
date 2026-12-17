pub mod subgraph;
use super::{
    Draft, Recipe, Reference,
    blocks::{Block, Op},
    combine::push,
};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    schema: String,
    name: String,
    inputs: Vec<String>,
    program: Vec<String>,
}

/// A named vector calculation. Inputs are explicit wires, never implicit host reads.
/// Every insertion is expanded into independently editable ordinary blocks.
#[derive(Debug, Clone, PartialEq)]
pub struct Fragment {
    name: String,
    inputs: Vec<String>,
    blocks: Vec<Block>,
}

impl Fragment {
    pub const MAX_BYTES: usize = 16 * 1024;
    pub const MAX_INPUTS: usize = 8;
    pub const MAX_PASSES: usize = 8;
    const SCHEMA: &'static str = "craft.fragment.1";

    /// Portable examples bundled only with author tools.
    pub const EXAMPLES: &'static [(&'static str, &'static [u8])] = &[
        ("Contour", include_bytes!("../../../../examples/fragments/Contour.fragment.json")),
        ("Return", include_bytes!("../../../../examples/fragments/Return.fragment.json")),
        ("Shelter", include_bytes!("../../../../examples/fragments/Shelter.fragment.json")),
        ("Ceiling", include_bytes!("../../../../examples/fragments/Ceiling.fragment.json")),
        ("Terrace", include_bytes!("../../../../examples/fragments/Terrace.fragment.json")),
    ];

    pub fn example(name: &str) -> Result<Self, String> {
        let (_, bytes) = Self::EXAMPLES.iter().find(|(id, _)| id.eq_ignore_ascii_case(name)).ok_or("Unknown fragment. Use craft-ext fragments.")?;
        Self::read(bytes)
    }

    fn external(op: Op) -> bool {
        op == Op::Source || op.portrait_only() || op.pulse_only() || op.formation_only() || op == Op::Outputs
    }

    /// Return the host reads at the edge of a branch. A sampled pixel hides its address calculation.
    pub fn suggested_inputs(blocks: &[Block], output: usize) -> Result<u128, String> {
        if blocks.len() > Block::LIMIT || output >= blocks.len() {
            return Err("Choose a block to export.".into());
        }
        let mut mask = 0u128;
        for (i, block) in blocks[..output].iter().enumerate() {
            if Self::external(block.op) {
                mask |= 1 << i;
            }
        }
        Ok(Block::dependencies_until(blocks, output, mask)? & mask)
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn inputs(&self) -> &[String] {
        &self.inputs
    }

    /// Number of additional blocks in the destination. Existing input blocks are reused.
    pub fn cost(&self) -> usize {
        self.blocks.len() - self.inputs.len()
    }

    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > Self::MAX_BYTES {
            return Err("Choose a fragment up to 16 KiB.".into());
        }
        let file: File = serde_json::from_slice(bytes).map_err(|e| format!("Invalid fragment. {e}"))?;
        if file.schema != Self::SCHEMA {
            return Err("Expected craft.fragment.1.".into());
        }
        Self::new(&file.name, &file.inputs, &file.program)
    }

    /// Define pure math, slider and color expressions using the same grammar as a named program.
    pub fn new(name: &str, inputs: &[impl AsRef<str>], program: &[impl AsRef<str>]) -> Result<Self, String> {
        if !crate::controls::label_ok(name) {
            return Err("Give the fragment a name of 1–32 letters, numbers or simple symbols.".into());
        }
        if !(1..=Self::MAX_INPUTS).contains(&inputs.len()) || program.is_empty() || inputs.len() + program.len() > Block::LIMIT {
            return Err("Use 1–8 inputs and at least one calculation within 128 blocks including inputs.".into());
        }
        let mut lines = Vec::with_capacity(inputs.len() + program.len());
        let mut ports = Vec::with_capacity(inputs.len());
        for input in inputs {
            let port = input.as_ref();
            if port.contains('=') || port.trim() != port || port.len() > 32 {
                return Err("Use a variable name for each input.".into());
            }
            lines.push(format!("{port} = value 0"));
            ports.push(port.to_string());
        }
        for line in program {
            if line.as_ref().len() > 256 {
                return Err("A fragment line exceeds 256 bytes.".into());
            }
            lines.push(line.as_ref().to_string());
        }
        let mut draft = Draft::from(Recipe::new("studio.fragment.math", [1, 0, 0], Reference::Grade.defaults())?);
        draft.program = Some(lines);
        let blocks = draft.blocks()?;
        if blocks.iter().any(|b| Self::external(b.op)) {
            return Err("Declare the source as a named input and connect it on insertion.".into());
        }
        if Block::dependencies(&blocks, blocks.len() - 1)?.count_ones() as usize != blocks.len() {
            return Err("Every input and calculation must contribute to the final result.".into());
        }
        if Self::lines(&blocks, ports.len())?.iter().any(|line| line.len() > 256) {
            return Err("A normalized calculation exceeds 256 bytes. Use shorter names or labels.".into());
        }
        Ok(Self { name: name.into(), inputs: ports, blocks })
    }

    fn lines(blocks: &[Block], inputs: usize) -> Result<Vec<String>, String> {
        blocks.iter().enumerate().skip(inputs).map(|(i, b)| b.line(&blocks[..i])).collect()
    }

    /// Read the portable body for inspection before connecting its inputs.
    pub fn program(&self) -> Result<Vec<String>, String> {
        Self::lines(&self.blocks, self.inputs.len())
    }

    pub fn source(&self) -> Result<Vec<u8>, String> {
        let file = File { schema: Self::SCHEMA.into(), name: self.name.clone(), inputs: self.inputs.clone(), program: self.program()? };
        let data = serde_json::to_vec_pretty(&file).map_err(|e| e.to_string())?;
        if data.len() > Self::MAX_BYTES {
            return Err("Fragment exceeds 16 KiB.".into());
        }
        Ok(data)
    }

    /// Capture one branch. Traversal stops at each named input, leaving its upstream work in the draft.
    pub fn extract(draft: &Draft, name: &str, output: &str, inputs: &[impl AsRef<str>]) -> Result<Self, String> {
        let blocks = draft.blocks()?;
        let end = blocks.iter().position(|b| b.name == output).ok_or("Choose an existing output.")?;
        if blocks[end].op == Op::Outputs {
            return Err("Choose one branch feeding outputs.".into());
        }
        if !(1..=Self::MAX_INPUTS).contains(&inputs.len()) {
            return Err("Choose 1–8 earlier blocks as inputs.".into());
        }
        let mut remap = [0u8; Block::LIMIT];
        let mut local = Vec::new();
        let mut ports = 0u128;
        for input in inputs {
            let name = input.as_ref();
            let index =
                blocks[..end].iter().position(|b| b.name == name).ok_or_else(|| format!("Choose an input before {output}. Missing {name}."))?;
            if ports & (1 << index) != 0 {
                return Err(format!("Input {name} is already present."));
            }
            ports |= 1 << index;
            remap[index] = local.len() as u8;
            local.push(Block::new(name, Op::Value));
        }
        let active = Block::dependencies_until(&blocks, end, ports)?;
        if active & ports != ports {
            return Err("Choose inputs that reach the output without passing through another chosen input.".into());
        }
        for (index, b) in blocks[..=end].iter().enumerate() {
            if active & !ports & (1 << index) == 0 {
                continue;
            }
            if Self::external(b.op) {
                return Err(format!("Select {} as an input. Fragments cannot read editor data directly.", b.name));
            }
            let mut copy = b.clone();
            for slot in &mut copy.inputs[..b.op.ports().len()] {
                *slot = remap[usize::from(*slot)];
            }
            remap[index] = local.len() as u8;
            local.push(copy);
        }
        Self::new(name, inputs, &Self::lines(&local, inputs.len())?)
    }

    /// Insert after a block and reconnect all its downstream consumers to the fragment result.
    /// Each (input, block) pair must name the selected block or one of its predecessors.
    pub fn insert(&self, draft: &Draft, after: &str, connections: &[(&str, &str)]) -> Result<Draft, String> {
        self.iterate(draft, after, connections, &self.inputs[0], 1)
    }

    fn plan(&self, feedback: &str, passes: usize) -> Result<(usize, u128, usize), String> {
        if !(1..=Self::MAX_PASSES).contains(&passes) {
            return Err(format!("Choose 1–{} passes.", Self::MAX_PASSES));
        }
        let port = self.inputs.iter().position(|n| n == feedback).ok_or("Choose a fragment input to receive each result.")?;
        let mut varying = 1u128 << port;
        for (i, b) in self.blocks.iter().enumerate().skip(self.inputs.len()) {
            if b.inputs[..b.op.ports().len()].iter().any(|&arg| varying & (1u128 << arg) != 0) {
                varying |= 1 << i;
            }
        }
        let per_pass = varying.count_ones() as usize - 1;
        Ok((port, varying, self.cost() + (passes - 1) * per_pass))
    }

    /// Additional blocks after expanding repeated calculations and sharing controls and invariant branches.
    pub fn iteration_cost(&self, feedback: &str, passes: usize) -> Result<usize, String> {
        self.plan(feedback, passes).map(|(_, _, cost)| cost)
    }

    /// Feed the previous result into one input. Keep the other wires fixed. Expand at author time only.
    pub fn iterate(&self, draft: &Draft, after: &str, connections: &[(&str, &str)], feedback: &str, passes: usize) -> Result<Draft, String> {
        let (port, varying, cost) = self.plan(feedback, passes)?;
        let mut blocks = draft.blocks()?;
        let at = blocks.iter().position(|b| b.name == after).ok_or("Choose an existing block to transform.")?;
        if blocks[at].op == Op::Outputs {
            return Err("Insert into a branch before the outputs block.".into());
        }
        if blocks.len() + cost > Block::LIMIT {
            return Err(format!("This fragment adds {} blocks. Only {} slots remain.", cost, Block::LIMIT - blocks.len()));
        }
        if connections.len() != self.inputs.len() {
            return Err("Connect every named input exactly once.".into());
        }
        let mut refs = [0u8; Block::LIMIT];
        for (i, port) in self.inputs.iter().enumerate() {
            let &(_, source) = connections.iter().find(|(name, _)| *name == port.as_str()).ok_or_else(|| format!("Connect {port}."))?;
            let index =
                blocks[..=at].iter().position(|b| b.name == source).ok_or_else(|| format!("Connect {port} to a block at or before {after}."))?;
            refs[i] = index as u8;
        }
        if !refs[..self.inputs.len()].contains(&(at as u8)) {
            return Err(format!("Connect at least one input to {after}."));
        }
        let original = blocks.len();
        for block in &mut blocks[at + 1..] {
            for slot in &mut block.inputs[..block.op.ports().len()] {
                if usize::from(*slot) >= at {
                    *slot += cost as u8;
                }
            }
        }
        let mut body = self.blocks.clone();
        super::combine::reserve_points(&blocks, &mut body);
        for pass in 0..passes {
            if pass != 0 {
                refs[port] = refs[self.blocks.len() - 1];
            }
            for (i, block) in body.iter().enumerate().skip(self.inputs.len()) {
                if pass != 0 && varying & (1 << i) == 0 {
                    continue;
                }
                let mut copy = block.clone();
                for slot in &mut copy.inputs[..block.op.ports().len()] {
                    *slot = refs[usize::from(*slot)];
                }
                refs[i] = (at + 1 + blocks.len() - original) as u8;
                push(&mut blocks, copy);
            }
        }
        blocks[at + 1..].rotate_right(cost);
        draft.with_blocks(&blocks)
    }
}
