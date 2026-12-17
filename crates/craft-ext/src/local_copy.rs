use super::{Result, line};
use craft_plugin_review::local_copy::{Action, Proposal};
use sha2::{Digest, Sha256};
use std::path::Path;

pub const USAGE: &str = "craft-ext local-copy <stage|retire|restore> <source> <library-folder> [--confirm <operation-key>] [--json]";

#[derive(Debug)]
pub struct ReportFailed(String);

impl std::fmt::Display for ReportFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Copy operation completed. Report could not be written. Check the destination before retrying. {}", self.0)
    }
}
impl std::error::Error for ReportFailed {}

pub fn run(args: &[&str]) -> Result<()> {
    let json = args.last() == Some(&"--json");
    let args = args.strip_suffix(&["--json"]).unwrap_or(args);
    let (action, source, folder, key) = match args {
        ["--help" | "-h"] => return line(USAGE),
        [a, s, f] => (*a, *s, *f, None),
        [a, s, f, "--confirm", key] => (*a, *s, *f, Some(*key)),
        _ => return Err(USAGE.into()),
    };
    if [source, folder].iter().any(|p| p.is_empty() || p.starts_with('-')) {
        return Err(USAGE.into());
    }
    let action = match action {
        "stage" => Action::Stage,
        "retire" => Action::Retire,
        "restore" => Action::Restore,
        _ => return Err(USAGE.into()),
    };
    let proposal = Proposal::inspect(action, Path::new(source), Path::new(folder))?;
    let summary = proposal.summary();
    let bytes = serde_json::to_vec(&("craft.local-copy.1", summary))?;
    let operation: String = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
    let confirmed = key.is_some();
    let report = if json {
        serde_json::to_string_pretty(&serde_json::json!({
            "format": "craft.local-copy.1", "operation": operation, "confirmed": confirmed, "summary": summary
        }))?
    } else {
        let mut rows = vec![
            format!("{action:?} {} {:?} · {:?}", summary.id, summary.version, summary.source),
            format!("Destination {:?}", summary.destination),
            format!("File SHA-256 {}", summary.digest),
        ];
        for entry in &summary.entries {
            rows.push(format!("Off · {} {:?} · {}", entry.id, entry.version, entry.digest));
        }
        rows.push(if confirmed {
            "Copy operation complete. Refresh the library to see the result.".into()
        } else {
            format!("Read only. To proceed in this trusted local folder repeat with --confirm {operation}")
        });
        rows.join("\n")
    };
    if let Some(key) = key {
        if key != operation {
            return Err("The reviewed operation changed. Inspect this action, source and folder again.".into());
        }
        let digest = summary.digest.clone();
        proposal.confirm(&digest)?;
        return line(&report).map_err(|error| ReportFailed(error.to_string()).into());
    }
    line(&report)
}
