//! Stage a validated, immutable snapshot before replacing the author's current draft.
use super::{Descriptor, Path, Tool, Ui, inspect, inspection};
use craft_plugin_review::compose::{Graph, MAX_BYTES, Op};

pub(super) struct Import {
    pub(super) tool: Tool,
    output: Descriptor,
    draft: String,
    steps: Vec<(String, String)>,
}

impl Import {
    pub(super) fn open(path: &Path) -> Result<Self, String> {
        let bytes = craft_ext::bounded(path, MAX_BYTES).map_err(|e| e.to_string())?;
        Self::read(&bytes)
    }

    fn read(bytes: &[u8]) -> Result<Self, String> {
        let graph = Graph::read(bytes)?;
        let tool = graph.compile()?;
        let output = inspect(&tool)?;
        let draft = craft_ext::tool::draft_text(&tool)?;
        if Tool::read(draft.as_bytes())? != tool {
            return Err("The editable tool would change during conversion.".into());
        }
        let steps = graph.path()?.into_iter().map(|node| (node.name.clone(), describe(&node.op))).collect();
        Ok(Self { tool, output, draft, steps })
    }

    pub(super) fn show(&self, ui: &mut Ui) {
        let [a, b, c] = self.tool.version;
        ui.heading("Review operation graph");
        ui.strong(self.tool.title.as_str());
        ui.label(format!("{} · {a}.{b}.{c}", self.tool.id));
        ui.label("The editor applies these steps together after review. One Undo restores the project.");
        for (i, (name, action)) in self.steps.iter().enumerate() {
            ui.separator();
            ui.strong(format!("{}. {name}", i + 1));
            ui.label(action);
        }
        ui.separator();
        inspection(ui, &self.output);
        ui.collapsing("Compiled tool JSON", |ui| {
            ui.monospace(self.draft.as_str());
        });
        ui.label("Conversion creates an unsaved tool from this snapshot. Keep the original graph to edit connections later.");
    }
}

fn describe(op: &Op) -> String {
    match op {
        Op::Selection => "Use the current pixel selection, including feathering, as coverage. Leave the selection unchanged.".into(),
        Op::Channels { blend, invert } => {
            let inversion = if *invert { " and invert the result" } else { "" };
            format!("Combine two chosen alpha channels with {blend:?}{inversion}. Save the coverage as a new alpha channel.")
        }
        Op::Mask(m) => format!("Read {:?} from selected pixels on the active layer. Create private coverage for the new layers.", m.source),
        Op::Repair(r) => format!(
            "Retouch selected pixels with detail and tone radii of {} and {} px. Add a masked correction layer.",
            r.detail_radius, r.tone_radius
        ),
        Op::Curves(c) => format!("Use the coverage above to add a masked Curves layer with {} control points.", c.cost()),
        Op::Tile(tile) => format!(
            "Generate a private RGBA tile from seed {} on a {} × {} cell grid. No document pixels are read.",
            tile.seed, tile.cells[0], tile.cells[1]
        ),
        Op::Cycle { period, frames, travel } => format!(
            "Repeat a {} × {} px tile for {frames} frames with travel of {} by {} tiles. Review one solid in EffectCraft or one destination bin in FilmCraft.",
            period[0], period[1], travel[0], travel[1]
        ),
        Op::Quiet(q) => format!(
            "Read linked audio for pauses of at least {} ms. Trim approved picture and audio spans and remap approved caption tracks.",
            q.min_pause_ms
        ),
        Op::Notes { prefix } => format!(
            "Use the chosen cuts to propose join comments beginning with “{prefix}” and shifts to existing markers. Each change requires approval."
        ),
    }
}

/// Saving a graph copy is separate from the designer's source/package pair.
pub(super) fn export(ui: &mut Ui, tool: &Tool) -> Option<Result<String, String>> {
    if !Graph::supports(&tool.command) {
        return None;
    }
    ui.small("Graph copies use generated step names. Keep the original for custom labels.");
    if !ui.button("Save operation graph copy…").clicked() {
        return None;
    }
    let path = super::FileDialog::new().add_filter("Operation graph", &["json"]).set_file_name(format!("{}.graph.json", tool.id)).save_file()?;
    Some(craft_ext::tool::compose::save_graph(tool, &path))
}

#[cfg(test)]
mod tests;
