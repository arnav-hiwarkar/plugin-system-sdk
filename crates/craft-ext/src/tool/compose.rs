//! Compile an author graph offline and inspect the exact package its editable output builds.
use super::{inspect, source, summary};
use crate::{Destination, bounded, publish_with};
use craft_plugin_review::{
    compose::{Graph, MAX_BYTES},
    tool::Tool,
};
use std::path::Path;

pub const USAGE: &str = "craft-ext compose <graph.json> [--output <new.json>]\ncraft-ext compose --from-tool <tool.json> --output <new.graph.json>";

/// Write a separate editable graph. Never replace the tool, an existing graph or a package.
pub fn save_graph(tool: &Tool, path: &Path) -> Result<String, String> {
    let graph = Graph::from_tool(tool)?;
    let bytes = graph.editable_bytes()?;
    let package = tool.pack()?;
    let report = summary(&inspect(&package)?);
    publish_with(path, &bytes, Destination::New).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(format!("Saved {} steps to {} with generated node names.\n{report}", graph.nodes.len(), path.display()))
}

pub fn command(args: &[&str]) -> Result<String, String> {
    let (input, output) = match args {
        ["--help" | "-h"] => return Ok(USAGE.into()),
        ["--from-tool", input, "--output", output] => {
            let bytes = super::read_source(Path::new(input))?;
            return save_graph(&Tool::read(&bytes)?, Path::new(output));
        }
        ["--from-tool", ..] => return Err(USAGE.into()),
        [input] => (input, None),
        [input, "--output", output] => (input, Some(Path::new(output))),
        _ => return Err(USAGE.into()),
    };
    let bytes = bounded(Path::new(input), MAX_BYTES).map_err(|e| e.to_string())?;
    let tool = Graph::read(&bytes)?.compile()?;
    let editable = source(&tool)?;
    let report = summary(&inspect(&tool.pack()?)?);
    if let Some(path) = output {
        publish_with(path, &editable, Destination::New).map_err(|e| format!("{}: {e}", path.display()))?;
        return Ok(format!("Saved {}\n{report}", path.display()));
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use craft_plugin_review::tool::Command;
    use std::fs;

    #[test]
    fn graph_exports_preserve_custom_ids_and_refuse_every_existing_destination() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("owned.json");
        let output = dir.path().join("steps.json");
        let tool = crate::tool::starter("tile-motion", "org.example.animated").unwrap();
        let original = source(&tool).unwrap();
        fs::write(&input, &original).unwrap();
        let export = ["--from-tool", input.to_str().unwrap(), "--output", output.to_str().unwrap()];
        assert!(command(&export).unwrap().contains("Saved 2 steps"));
        let graph = fs::read(&output).unwrap();
        assert_eq!(Graph::read(&graph).unwrap().compile().unwrap().pack().unwrap(), tool.pack().unwrap());
        assert!(command(&export).is_err());
        assert!(command(&["--from-tool", export[1], "--output", export[1]]).is_err());
        assert_eq!(fs::read(&output).unwrap(), graph);
        assert_eq!(fs::read(&input).unwrap(), original);
    }

    #[test]
    fn dense_curves_use_compact_source_for_inspection_and_export() {
        let points: Vec<_> = (100u8..116).map(|v| [v, v]).collect();
        let curves = serde_json::json!({"points":points, "red":points, "green":points, "blue":points});
        let mut nodes = vec![serde_json::json!({"name":"base","op":{"Channels":{"blend":"Subtract","invert":false}}})];
        let mut edges = Vec::new();
        let mut prior = "base".to_owned();
        for i in 1..=4 {
            let next = format!("pass{i}");
            nodes.push(serde_json::json!({"name":next, "op":{"Curves":curves}}));
            edges.push(serde_json::json!({"from":prior,"to":next,"port":"Layers"}));
            prior = next;
        }
        let graph = serde_json::json!({"schema":"craft.compose.1","id":"studio.example.dense","title":"Dense","version":[1,0,0],
            "nodes":nodes,"edges":edges,"output":prior});
        let tool = Graph::read(&serde_json::to_vec(&graph).unwrap()).unwrap().compile().unwrap();
        assert!(serde_json::to_vec_pretty(&tool).unwrap().len() > craft_plugin_review::tool::MAX_BYTES);
        assert_eq!(Tool::read(&source(&tool).unwrap()).unwrap(), tool);
        assert!(inspect(&tool.pack().unwrap()).is_ok());
    }

    #[test]
    fn inspection_matches_export_and_never_replaces_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("graph.json");
        let output = dir.path().join("tool.json");
        let input = input.to_str().unwrap();
        let output = output.to_str().unwrap();
        let graph = r#"{
            "schema":"craft.compose.1","id":"studio.example.joins","version":[1,0,0],"title":"Join review",
            "nodes":[{"name":"pause","op":{"Quiet":{"enter":0.01,"leave":0.02,"window_ms":10,"min_pause_ms":500,"after_ms":120,"before_ms":80}}},
                     {"name":"label","op":{"Notes":{"prefix":"Check join"}}}],
            "edges":[{"from":"pause","to":"label","port":"Cuts"}],"output":"label"
        }"#;
        fs::write(input, graph).unwrap();
        let report = command(&[input]).unwrap();
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        let export = [input, "--output", output];
        assert!(command(&export).unwrap().ends_with(&report));
        let bytes = fs::read(output).unwrap();
        let tool = Tool::read(&bytes).unwrap();
        assert!(matches!(tool.command, Command::CutNotes { .. }));
        assert!(report.contains(tool.command.permission()));
        assert!(command(&export).is_err());
        assert_eq!(fs::read(output).unwrap(), bytes);
        assert!(command(&[input, "--output", input]).is_err());
        assert_eq!(fs::read_to_string(input).unwrap(), graph);
    }
}
