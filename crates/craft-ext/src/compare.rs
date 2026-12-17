use super::{Result, line};
use craft_plugin_review::update::compare_files;
use std::path::Path;

pub const USAGE: &str = "craft-ext compare <prior.craftplugin> <candidate.craftplugin> [--json]";

pub fn run(args: &[&str]) -> Result<()> {
    let (prior, candidate, json) = match args {
        ["--help" | "-h"] => return line(USAGE),
        [a, b] => (*a, *b, false),
        [a, b, "--json"] => (*a, *b, true),
        _ => return Err(USAGE.into()),
    };
    if [prior, candidate].iter().any(|p| p.is_empty() || p.starts_with('-')) {
        return Err(USAGE.into());
    }
    let report = compare_files(Path::new(prior), Path::new(candidate))?;
    if json {
        return line(&serde_json::to_string_pretty(&report)?);
    }
    for message in report.lines() {
        line(&message)?;
    }
    Ok(())
}
