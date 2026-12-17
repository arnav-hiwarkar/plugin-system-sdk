//! A library can contain independent packages, including broken ones.
//! Keep this separate from the stricter editable-pair audit.
use super::{Result, line};
use craft_plugin_review::Template;
use craft_plugin_review::library::{Catalog, Descriptor};
use serde::Serialize;
use std::path::Path;

#[derive(Serialize)]
struct Report<'a> {
    schema: &'static str,
    entries: Vec<Item<'a>>,
    rejected: Vec<Issue<'a>>,
}

#[derive(Serialize)]
struct Item<'a> {
    file: String,
    conflict: bool,
    descriptor: &'a Descriptor,
    example: Option<Example>,
}

#[derive(Serialize)]
struct Example {
    name: &'static str,
    description: &'static str,
    showcase: Option<&'static str>,
}

#[derive(Serialize)]
struct Issue<'a> {
    file: String,
    reason: String,
}

fn basename(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

impl<'a> Report<'a> {
    fn new(catalog: &'a Catalog, folder: &Path) -> Self {
        // Entry paths are for local reopening only. Do not serialize Catalog.
        let entries = catalog
            .entries
            .iter()
            .map(|entry| Item {
                file: basename(&entry.path),
                conflict: entry.conflict,
                descriptor: &entry.descriptor,
                example: Template::by_digest(&entry.descriptor.status.digest).map(|info| {
                    let Template { name, description, showcase, .. } = info.template;
                    Example { name, description, showcase }
                }),
            })
            .collect();
        let rejected = catalog
            .rejected
            .iter()
            .map(|(path, reason)| {
                let file = basename(path);
                let mut reason = reason.replace(path.to_string_lossy().as_ref(), &file);
                if folder.is_absolute() {
                    reason = reason.replace(folder.to_string_lossy().as_ref(), "<folder>");
                }
                Issue { file, reason }
            })
            .collect();
        Self { schema: "craft.library.1", entries, rejected }
    }
}

pub fn run(args: &[&str]) -> Result<()> {
    let (folder, json) = match args {
        [folder] => (*folder, false),
        [folder, "--json"] => (*folder, true),
        _ => return Err("Use library <folder> [--json].".into()),
    };
    if folder.is_empty() || folder.starts_with('-') {
        return Err("Choose a folder. Prefix a name beginning with a dash with ./".into());
    }
    let folder = Path::new(folder);
    let catalog = Catalog::scan(folder, || false)?;
    let report = Report::new(&catalog, folder);
    if json {
        return line(&serde_json::to_string_pretty(&report)?);
    }
    line(&format!("{} packages · all Off · {} rejected", report.entries.len(), report.rejected.len()))?;
    for entry in report.entries {
        let warning = if entry.conflict { " · ID conflict · separate these packages before review" } else { "" };
        line(&format!("{:?}{warning}", entry.file))?;
        describe(entry.descriptor)?;
        if let Some(example) = entry.example {
            line(&format!("  Example · {} · {}", example.name, example.description))?;
        }
    }
    for issue in report.rejected {
        line(&format!("Rejected {:?} · {}", issue.file, issue.reason))?;
    }
    Ok(())
}

pub(super) fn describe(d: &Descriptor) -> Result<()> {
    let [major, minor, patch] = d.status.version;
    line(&format!(
        "Off · {} · {} · {} v{major}.{minor}.{patch}\n  {} · SHA-256 {}\n  {}\n  {}",
        d.title, d.operation, d.status.id, d.status.schema, d.status.digest, d.permission, d.detail
    ))?;
    line(&format!("  Requirements · {}", d.contract.summary()))?;
    for target in &d.targets {
        line(&format!("  {:?} · {:?} · {} · {}", target.host, target.route, target.menu, target.selection))?;
        if let Some(reason) = &target.refusal {
            line(&format!("    Unsupported · {reason}"))?;
        }
    }
    Ok(())
}
