//! Reconstruct typed author input only for commands with a lossless graph representation.
use super::*;

impl Graph {
    /// Whether this operation has a graph representation. Settings still need validation.
    pub fn supports(command: &Command) -> bool {
        matches!(command, Command::Finish(_) | Command::CurveStack(_) | Command::Develop(_) | Command::TileMotion(_) | Command::CutNotes { .. })
    }

    /// Use canonical step names. A Tool retains operation settings and order, not author labels.
    pub fn from_tool(tool: &Tool) -> Result<Self, String> {
        tool.validate()?;
        let mut nodes = Vec::with_capacity(MAX_NODES);
        let mut add = |name: &str, op: Op| nodes.push(Node { name: name.into(), op });
        let rows: &[Curves] = match &tool.command {
            Command::Finish(f) => {
                add("mask", Op::Mask(f.matte.clone()));
                if let Some(repair) = &f.retouch {
                    add("repair", Op::Repair(repair.clone()));
                }
                &f.adjustments
            }
            Command::CurveStack(rows) => {
                add("selection", Op::Selection);
                rows
            }
            Command::Develop(d) => {
                add("channels", Op::Channels { blend: d.blend, invert: d.invert });
                &d.adjustments
            }
            Command::TileMotion(m) => {
                add("tile", Op::Tile(m.pattern.clone()));
                add("cycle", Op::Cycle { period: m.period, frames: m.frames, travel: m.travel });
                &[]
            }
            Command::CutNotes { quiet, prefix } => {
                add("pause", Op::Quiet(quiet.clone()));
                add("notes", Op::Notes { prefix: prefix.clone() });
                &[]
            }
            _ => return Err("Choose a finishing stack, selection curves, channel adjustments, cut notes or a looping texture.".into()),
        };
        for (index, row) in rows.iter().enumerate() {
            add(&format!("curves-{}", index + 1), Op::Curves(row.clone()));
        }
        let mut edges = Vec::with_capacity(nodes.len().saturating_sub(1));
        for pair in nodes.windows(2) {
            let port = pair[0].op.output().ok_or("Cannot connect a terminal step.")?;
            edges.push(Edge { from: pair[0].name.clone(), to: pair[1].name.clone(), port });
        }
        let output = nodes.last().ok_or("An operation graph needs an output.")?.name.clone();
        let graph = Self { schema: SCHEMA_ID.into(), id: tool.id.clone(), version: tool.version, title: tool.title.clone(), nodes, edges, output };
        if graph.compile()?.pack()? != tool.pack()? {
            return Err("Graph conversion would change this operation.".into());
        }
        Ok(graph)
    }

    /// Preserve explicit labels on a graph. Check compiled package bytes after serialization,
    /// including distinctions such as positive and negative zero that compare equal.
    pub fn editable_bytes(&self) -> Result<Vec<u8>, String> {
        let expected = self.compile()?.pack()?;
        let mut bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        if bytes.len() > MAX_BYTES {
            bytes = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        }
        if bytes.len() < MAX_BYTES {
            bytes.push(b'\n');
        }
        if Self::read(&bytes)?.compile()?.pack()? != expected {
            return Err("Exporting this graph would change the package.".into());
        }
        Ok(bytes)
    }
}
