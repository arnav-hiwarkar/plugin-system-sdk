//! Author-only plans. Only the lowered Tool crosses the review boundary.
mod export;

use crate::{
    develop::{Combine, Develop},
    finish::Finish,
    tool::{self, Command, Tool},
};
use craft_field::{
    adjust::Curves,
    matte::Matte,
    pattern::{Motion, Pattern},
    quiet::Quiet,
    retouch::Retouch,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const SCHEMA_ID: &str = "craft.compose.1";
pub const MAX_BYTES: usize = 32 * 1024;
// A mask, optional repair and up to four adjustments.
pub const MAX_NODES: usize = 6;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Graph {
    pub schema: String,
    pub id: String,
    pub version: [u32; 3],
    pub title: String,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub output: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub name: String,
    pub op: Op,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Op {
    Mask(Matte),
    Channels { blend: Combine, invert: bool },
    Selection,
    Repair(Retouch),
    Curves(Curves),
    Tile(Pattern),
    Cycle { period: [u16; 2], frames: u16, travel: [i8; 2] },
    Quiet(Quiet),
    Notes { prefix: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edge {
    pub from: String,
    pub to: String,
    pub port: Port,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Port {
    Mask,
    Layers,
    Cuts,
    Texture,
}

impl Op {
    fn output(&self) -> Option<Port> {
        match self {
            Self::Mask(_) => Some(Port::Mask),
            Self::Channels { .. } | Self::Selection | Self::Repair(_) | Self::Curves(_) => Some(Port::Layers),
            Self::Tile(_) => Some(Port::Texture),
            Self::Quiet(_) => Some(Port::Cuts),
            Self::Cycle { .. } | Self::Notes { .. } => None,
        }
    }

    fn accepts(&self, port: Port) -> bool {
        matches!(
            (self, port),
            (Self::Repair(_), Port::Mask)
                | (Self::Curves(_), Port::Mask | Port::Layers)
                | (Self::Notes { .. }, Port::Cuts)
                | (Self::Cycle { .. }, Port::Texture)
        )
    }
}

impl Graph {
    /// Parse bounded author input. Call compile to check wiring and native constraints.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_BYTES {
            return Err("Reduce the graph to 32 KiB.".into());
        }
        serde_json::from_slice(bytes).map_err(|e| format!("Invalid graph. {e}"))
    }

    /// Resolve the unique path to the output. No native operation can fork or merge edits.
    /// Use this order to present the edit. Call `compile` to validate native settings and scope.
    pub fn path(&self) -> Result<Vec<&Node>, String> {
        if self.schema != SCHEMA_ID {
            return Err(format!("Expected {SCHEMA_ID}."));
        }
        if !(1..=MAX_NODES).contains(&self.nodes.len()) || self.edges.len() >= MAX_NODES {
            return Err(format!("Use 1 to {MAX_NODES} nodes and at most {} edges.", MAX_NODES - 1));
        }
        let mut nodes = BTreeMap::new();
        for node in &self.nodes {
            let name = node.name.as_str();
            if !(1..=48).contains(&name.len()) || !name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')) {
                return Err("Use 1 to 48 ASCII letters, digits, underscores or hyphens per node name.".into());
            }
            if nodes.insert(name, node).is_some() {
                return Err(format!("Duplicate node {name}."));
            }
        }
        let lookup = |name: &str| nodes.get(name).copied().ok_or_else(|| format!("Unknown node {name:?}."));
        let mut current = lookup(&self.output)?;
        let mut inputs = BTreeMap::new();
        let mut used = BTreeSet::new();
        for edge in &self.edges {
            let from = lookup(&edge.from)?;
            let to = lookup(&edge.to)?;
            if from.op.output() != Some(edge.port) || !to.op.accepts(edge.port) {
                return Err(format!("Incompatible {:?} connection from {} to {}.", edge.port, from.name, to.name));
            }
            if inputs.insert(to.name.as_str(), from).is_some() {
                return Err(format!("Conflicting inputs for {}.", to.name));
            }
            if !used.insert(&from.name) {
                return Err(format!("Cannot branch from {} in one edit.", from.name));
            }
        }
        let mut path = Vec::new();
        loop {
            path.push(current);
            let Some(previous) = inputs.remove(current.name.as_str()) else { break };
            if previous.name == self.output {
                return Err(format!("Cycle at {}.", self.output));
            }
            current = previous;
        }
        if let Some(unused) = self.nodes.iter().find(|node| !path.contains(node)) {
            return Err(format!("{} is unused or in a disconnected cycle. Connect every node to {}.", unused.name, self.output));
        }
        path.reverse();
        Ok(path)
    }

    pub fn compile(&self) -> Result<Tool, String> {
        let path = self.path()?;
        let command = lower(&path)?;
        let tool = Tool { schema: tool::SCHEMA_ID.into(), id: self.id.clone(), version: self.version, title: self.title.clone(), command };
        tool.validate().map_err(|e| format!("Output {}: {e}", self.output))?;
        Ok(tool)
    }
}

fn lower(path: &[&Node]) -> Result<Command, String> {
    let Some((root, rest)) = path.split_first() else { return Err("Choose an output node.".into()) };
    if let Op::Tile(pattern) = &root.op {
        let [cycle] = rest else { return Err(format!("Connect {} to Cycle through Texture.", root.name)) };
        let Op::Cycle { period, frames, travel } = &cycle.op else { return Err("Expected a texture cycle.".into()) };
        return Ok(Command::TileMotion(Motion { pattern: pattern.clone(), period: *period, frames: *frames, travel: *travel }));
    }
    if let Op::Quiet(quiet) = &root.op {
        if let [notes] = rest
            && let Op::Notes { prefix } = &notes.op
        {
            return Ok(Command::CutNotes { quiet: quiet.clone(), prefix: prefix.clone() });
        }
        return Err(format!("Connect {} to Notes through Cuts.", root.name));
    }
    let (retouch, rows) = if let Some((first, rows)) = rest.split_first()
        && let Op::Repair(r) = &first.op
    {
        (Some(r.clone()), rows)
    } else {
        (None, rest)
    };
    let mut adjustments = Vec::new();
    for node in rows {
        let Op::Curves(curves) = &node.op else { return Err(format!("Expected curves at {}.", node.name)) };
        curves.validate().map_err(|e| format!("{}: {e}", node.name))?;
        adjustments.push(curves.clone());
    }
    match &root.op {
        Op::Mask(matte) => Ok(Command::Finish(Finish { matte: matte.clone(), retouch, adjustments })),
        Op::Channels { blend, invert } => Ok(Command::Develop(Develop { blend: *blend, invert: *invert, adjustments })),
        // A standalone Curves command may run on an unmasked movie clip.
        Op::Selection => Ok(Command::CurveStack(adjustments)),
        _ => Err(format!("Missing input at {}.", root.name)),
    }
}

#[cfg(test)]
mod tests;
