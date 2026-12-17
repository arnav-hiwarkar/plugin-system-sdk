//! Compile an author graph offline and inspect the exact package its editable output builds.
use super::{inspect, source, summary};
use crate::{Destination, bounded, publish_with};
use craft_plugin_review::compose::{Graph, MAX_BYTES};
use std::path::Path;

pub const USAGE: &str = "craft-ext compose <graph.json> [--output <new.json>]";

pub fn command(args: &[&str]) -> Result<String, String> {
    let (input, output) = match args {
        ["--help" | "-h"] => return Ok(USAGE.into()),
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
    use craft_plugin_review::tool::{Command, Tool};
    use std::fs;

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
