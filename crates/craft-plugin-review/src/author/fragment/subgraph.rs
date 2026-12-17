use super::{Block, Draft, Fragment, Op, Recipe, Reference, push};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    schema: String,
    sha256: String,
    entry: String,
    definitions: Vec<Definition>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Definition {
    name: String,
    inputs: Vec<(String, Kind)>,
    output: Kind,
    program: Vec<String>,
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Scalar,
    Field,
}

impl Kind {
    fn of(block: &Block, prior: &[Self]) -> Self {
        use Op::*;
        match block.op {
            Value | Slider | X | Y | Z | Dot | Length | Distance | Segment | BoxDistance | Diffuse => Self::Scalar,
            Add | Sub | Mul | Div | Min | Max | Abs | Sqrt | Sin | Cos | Floor | Fract | Fold | Median | Step | Smooth | Mix | Curve
                if block.inputs[..block.op.ports().len()].iter().all(|&i| prior.get(usize::from(i)) == Some(&Self::Scalar)) =>
            {
                Self::Scalar
            }
            _ => Self::Field,
        }
    }

    fn check(self, actual: Self, port: &str) -> Result<(), String> {
        if self == Self::Scalar && actual != Self::Scalar {
            return Err(format!("{port} needs a scalar. Choose a number or extract one channel with x, y or z."));
        }
        Ok(())
    }
}

/// A self-contained, content-pinned library with one selected entry.
/// Only the expanded calculation is inserted into a draft.
pub struct Subgraph {
    file: File,
    body: Fragment,
}

impl Subgraph {
    pub const MAX_BYTES: usize = 32 * 1024;
    pub const EXAMPLE: &'static [u8] = include_bytes!("../../../../../examples/graphs/Dusk.subgraph.json");

    /// Verify the embedded pin before resolving any calls.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        Self::parse(bytes, false)
    }

    /// Explicitly accept edited definitions and generate a new pin after validation.
    pub fn repin(bytes: &[u8]) -> Result<Self, String> {
        Self::parse(bytes, true)
    }

    fn parse(bytes: &[u8], repin: bool) -> Result<Self, String> {
        if bytes.len() > Self::MAX_BYTES {
            return Err("Use a subgraph up to 32 KiB.".into());
        }
        let mut file: File = serde_json::from_slice(bytes).map_err(|e| format!("Invalid subgraph. {e}"))?;
        if file.schema != "craft.subgraph.1" || !(1..=16).contains(&file.definitions.len()) {
            return Err("Use craft.subgraph.1 with 1–16 definitions.".into());
        }
        let content = serde_json::to_vec(&(&file.schema, &file.entry, &file.definitions)).map_err(|e| e.to_string())?;
        let pin = crate::package_digest(&content);
        if !repin && pin != file.sha256 {
            return Err("Subgraph pin mismatch. Review the edited definitions before creating a new pin.".into());
        }
        file.sha256 = pin;
        let defs = &file.definitions;
        for (i, def) in defs.iter().enumerate() {
            if !def.name.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
                || !def.name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                || def.name.len() > 32
                || defs[..i].iter().any(|d| d.name == def.name)
            {
                return Err("Give each definition a unique identifier of 1–32 characters starting with a letter.".into());
            }
        }
        let index = defs.iter().position(|d| d.name == file.entry).ok_or("Unknown subgraph entry.")?;
        let mut cache = vec![None; defs.len()];
        resolve(defs, index, 0, &mut cache)?;
        let body = cache[index].take().ok_or("Missing entry.")?;
        if cache.iter().flatten().count() + 1 != defs.len() {
            return Err("Remove definitions that the entry does not use.".into());
        }
        Ok(Self { file, body })
    }

    /// Editable source retaining calls and the pin.
    pub fn source(&self) -> Result<Vec<u8>, String> {
        let mut bytes = serde_json::to_vec_pretty(&self.file).map_err(|e| e.to_string())?;
        if bytes.len() > Self::MAX_BYTES {
            bytes = serde_json::to_vec(&self.file).map_err(|e| e.to_string())?;
        }
        if bytes.len() > Self::MAX_BYTES {
            return Err("Pinned source exceeds 32 KiB.".into());
        }
        Ok(bytes)
    }

    pub fn pin(&self) -> &str {
        &self.file.sha256
    }

    /// Inspect the fully expanded program and its cost before committing an edit.
    pub fn expanded(&self) -> &Fragment {
        &self.body
    }

    pub fn input_kind(&self, name: &str) -> Option<&'static str> {
        let entry = self.file.definitions.iter().find(|d| d.name == self.file.entry)?;
        let (_, kind) = entry.inputs.iter().find(|(n, _)| n == name)?;
        Some(if *kind == Kind::Scalar { "scalar" } else { "field" })
    }

    /// Check each connected input against a prefix ending at the insertion point.
    pub fn check_inputs(&self, prefix: &[Block], connections: &[(&str, &str)]) -> Result<(), String> {
        if prefix.len() > Block::LIMIT || connections.len() != self.body.inputs().len() {
            return Err("Connect each input exactly once within the block limit.".into());
        }
        let mut kinds = Vec::new();
        for b in prefix {
            if b.op == Op::Outputs || b.inputs[..b.op.ports().len()].iter().any(|&i| usize::from(i) >= kinds.len()) {
                return Err("Choose an earlier calculation with a single outlet.".into());
            }
            kinds.push(Kind::of(b, &kinds));
        }
        for port in self.body.inputs() {
            let &(_, source) = connections.iter().find(|(name, _)| *name == port.as_str()).ok_or_else(|| format!("Connect {port}."))?;
            let i = prefix.iter().position(|b| b.name == source).ok_or_else(|| format!("Connect {port} to an earlier node."))?;
            if self.input_kind(port) == Some("scalar") {
                Kind::Scalar.check(kinds[i], port)?;
            }
        }
        if !prefix.last().is_some_and(|b| connections.iter().any(|&(_, source)| source == b.name)) {
            return Err("Connect the selected block to at least one input.".into());
        }
        Ok(())
    }

    /// Verify the caller's pin and every input against the pre-edit graph, then insert once.
    pub fn insert(&self, expected: &str, draft: &Draft, after: &str, connections: &[(&str, &str)]) -> Result<Draft, String> {
        if expected != self.pin() {
            return Err("The requested subgraph revision has changed.".into());
        }
        let blocks = draft.blocks()?;
        let at = blocks.iter().position(|b| b.name == after).ok_or("Choose an existing block.")?;
        self.check_inputs(&blocks[..=at], connections)?;
        self.body.insert(draft, after, connections)
    }
}

fn resolve(defs: &[Definition], index: usize, visiting: u16, cache: &mut [Option<Fragment>]) -> Result<(), String> {
    if cache[index].is_some() {
        return Ok(());
    }
    let def = &defs[index];
    if visiting & (1 << index) != 0 {
        return Err(format!("Subgraph cycle through {}.", def.name));
    }
    if !(1..=Fragment::MAX_INPUTS).contains(&def.inputs.len()) || def.program.is_empty() || def.inputs.len() + def.program.len() > Block::LIMIT {
        return Err("Use 1–8 inputs and at least one calculation within 128 blocks.".into());
    }
    let mut lines = Vec::new();
    let mut calls = Vec::new();
    let mut kinds = Vec::new();
    let mut ports = Vec::new();
    for (name, kind) in &def.inputs {
        if name.contains('=') || name.trim() != name {
            return Err("Use an identifier for each input.".into());
        }
        ports.push(name);
        kinds.push(*kind);
        lines.push(format!("{name} = value 0"));
    }
    for line in &def.program {
        if line.len() > 256 {
            return Err("Keep subgraph lines within 256 bytes.".into());
        }
        let (name, expr) = line.split_once('=').ok_or("Expected an assignment.")?;
        let mut words = expr.split_whitespace();
        if words.next() == Some("call") {
            let target = words.next().ok_or("Name the subgraph to call.")?;
            let j = defs.iter().position(|d| d.name == target).ok_or_else(|| format!("Unknown subgraph {target}."))?;
            resolve(defs, j, visiting | (1 << index), cache)?;
            calls.push(Some((j, words.collect::<Vec<_>>())));
            lines.push(format!("{name} = value 0"));
        } else {
            calls.push(None);
            lines.push(line.clone());
        }
    }
    let mut local = Draft::from(Recipe::new("studio.subgraph.math", [1, 0, 0], Reference::Grade.defaults())?);
    local.program = Some(lines);
    let parsed = local.blocks()?;
    let mut flat = parsed[..ports.len()].to_vec();
    let mut refs: Vec<u8> = (0..ports.len() as u8).collect();
    for (step, call) in calls.into_iter().enumerate() {
        let i = ports.len() + step;
        let node = &parsed[i];
        if let Some((j, args)) = call {
            let callee = &defs[j];
            let body = cache[j].as_ref().ok_or("Unresolved subgraph.")?;
            if args.len() != callee.inputs.len() {
                return Err(format!("{} needs {} inputs.", callee.name, callee.inputs.len()));
            }
            if flat.len() + body.cost() > Block::LIMIT {
                return Err(format!("Expanding {} exceeds the 128 block limit.", def.name));
            }
            let mut wires = Vec::new();
            for ((port, kind), arg) in callee.inputs.iter().zip(args) {
                let k = parsed[..i].iter().position(|b| b.name == arg).ok_or_else(|| format!("Define {arg} before calling {}.", callee.name))?;
                kind.check(kinds[k], port)?;
                wires.push(refs[k]);
            }
            let mut incoming = body.blocks.clone();
            super::super::combine::reserve_points(&flat, &mut incoming);
            for (k, mut b) in incoming.into_iter().enumerate().skip(callee.inputs.len()) {
                for slot in &mut b.inputs[..b.op.ports().len()] {
                    *slot = wires[usize::from(*slot)];
                }
                b.name = if k + 1 == body.blocks.len() { node.name.clone() } else { format!("inner{}", flat.len()) };
                wires.push(push(&mut flat, b));
            }
            kinds.push(callee.output);
        } else {
            if flat.len() == Block::LIMIT {
                return Err("Expanded subgraph exceeds 128 blocks.".into());
            }
            kinds.push(Kind::of(node, &kinds));
            let mut b = node.clone();
            for slot in &mut b.inputs[..b.op.ports().len()] {
                *slot = refs[usize::from(*slot)];
            }
            push(&mut flat, b);
        }
        refs.push((flat.len() - 1) as u8);
    }
    def.output.check(*kinds.last().ok_or("Missing result.")?, &def.name)?;
    cache[index] = Some(Fragment::new(&def.name, &ports, &Fragment::lines(&flat, ports.len())?)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::{Draft, Subgraph, recipe::Recipe, reference::Reference};
    use serde_json::{Value, json};

    fn draft() -> Draft {
        let mut d = Draft::from(Recipe::new("studio.test.dusk", [1, 0, 0], Reference::Grade.defaults()).unwrap());
        d.program = Some(["amount = value 0.4", "rgb = source", "end = mul rgb amount"].map(String::from).to_vec());
        d
    }

    fn edit(change: impl FnOnce(&mut Value)) -> Vec<u8> {
        let mut v: Value = serde_json::from_slice(Subgraph::EXAMPLE).unwrap();
        change(&mut v["definitions"]);
        serde_json::to_vec(&v).unwrap()
    }

    #[test]
    fn repeated_calls_share_inputs_and_pack_like_hand_written_blocks() {
        let graph = Subgraph::read(Subgraph::EXAMPLE).unwrap();
        let original = draft();
        let saved = original.source().unwrap();
        let result = graph.insert(graph.pin(), &original, "rgb", &[("amount", "amount"), ("image", "rgb")]).unwrap();
        assert_eq!(result.blocks().unwrap().len(), original.blocks().unwrap().len() + graph.expanded().cost());
        assert_eq!(original.source().unwrap(), saved);
        let mut manual = original.clone();
        manual.program = Some(
            [
                "amount = value 0.4",
                "rgb = source",
                "a = vector 0.18 0.23 0.44",
                "b = mix rgb a amount",
                "c = vector 0.18 0.23 0.44",
                "d = mix b c amount",
                "end = mul d amount",
            ]
            .map(String::from)
            .to_vec(),
        );
        let reopened = Draft::read(&result.source().unwrap()).unwrap();
        assert_eq!(reopened.recipe().unwrap().pack().unwrap(), manual.recipe().unwrap().pack().unwrap());
        assert_eq!(Subgraph::read(&graph.source().unwrap()).unwrap().pin(), graph.pin());
    }

    #[test]
    fn edited_dependency_requires_explicit_repin_and_cannot_replace_an_old_revision() {
        let old = Subgraph::read(Subgraph::EXAMPLE).unwrap();
        let edited = edit(|defs| defs[1]["program"][0] = json!("tint = vector 0.25 0.23 0.44"));
        assert!(Subgraph::read(&edited).is_err());
        let new = Subgraph::repin(&edited).unwrap();
        assert_ne!(new.pin(), old.pin());
        assert!(new.insert(old.pin(), &draft(), "rgb", &[("image", "rgb"), ("amount", "amount")]).is_err());
    }

    #[test]
    fn reject_late_missing_duplicate_and_non_scalar_connections() {
        let g = Subgraph::read(Subgraph::EXAMPLE).unwrap();
        for connections in [
            [("image", "end"), ("amount", "amount")],
            [("image", "rgb"), ("amount", "rgb")],
            [("image", "rgb"), ("amount", "missing")],
            [("image", "rgb"), ("image", "amount")],
        ] {
            assert!(g.insert(g.pin(), &draft(), "rgb", &connections).is_err());
        }
    }

    #[test]
    fn reject_recursive_calls_incompatible_ports_forward_edges_and_external_references() {
        for line in [
            "wash = call Dusk pixel weight",
            "wash = call Shade pixel weight",
            "wash = call ../Shade pixel weight",
            "wash = mix pixel tint later",
            "wash = source",
        ] {
            assert!(Subgraph::repin(&edit(|defs| defs[1]["program"][1] = json!(line))).is_err(), "{line}");
        }
        assert!(Subgraph::repin(&edit(|defs| defs[0]["program"][0] = json!("first = call Shade amount image"))).is_err());
        assert!(Subgraph::repin(&edit(|defs| defs[1]["output"] = json!("scalar"))).is_err());
    }

    #[test]
    fn count_expansion_against_library_and_destination_limits() {
        let chain = |n: usize| {
            edit(|defs| {
                let mut input = "image".to_string();
                let mut lines = Vec::new();
                for i in 0..n {
                    lines.push(format!("s{i} = call Shade {input} amount"));
                    input = format!("s{i}");
                }
                defs[0]["program"] = json!(lines);
            })
        };
        let g = Subgraph::repin(&chain(63)).unwrap();
        assert!(g.insert(g.pin(), &draft(), "rgb", &[("amount", "amount"), ("image", "rgb")]).is_err());
        assert!(Subgraph::repin(&chain(64)).is_err());
    }
}
