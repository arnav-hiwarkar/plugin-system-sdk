use super::{Result, line};
use craft_ext::{bounded, pair};
use craft_plugin_review::{glow::MAX_PACKAGE_BYTES, recipe::API};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

const MAX_PAIRS: usize = 256;
const MAX_ENTRIES: usize = 1024;

#[derive(Serialize)]
struct Package {
    name: String,
    id: String,
    version: [u32; 3],
    api: [u16; 2],
    operation: &'static str,
    permission: &'static str,
    sha256: String,
    source_sha256: String,
    destinations: Vec<Target>,
}

#[derive(Serialize)]
struct Target {
    editor: &'static str,
    menu: &'static str,
    selection: &'static str,
}

pub fn run(args: &[&str]) -> Result<()> {
    let (args, json) = match args {
        [args @ .., "--json"] => (args, true),
        _ => (args, false),
    };
    let (folder, editor) = match args {
        [folder] => (*folder, None),
        [folder, "--for", editor] => (*folder, Some(*editor)),
        _ => return Err("Use audit <folder> [--for <editor>] [--json].".into()),
    };
    let packages = audit(Path::new(folder), editor)?;
    let mut counts = BTreeMap::new();
    for target in packages.iter().flat_map(|p| &p.destinations) {
        *counts.entry(target.editor).or_insert(0usize) += 1;
    }
    if json {
        return line(&serde_json::to_string_pretty(&serde_json::json!({
            "schema":"craft.audit.1","supported_api":API,"counts":counts,"packages":packages
        }))?);
    }
    line(&format!("{} matching source and package pairs · all Off", packages.len()))?;
    for (name, n) in counts {
        line(&format!("{name} · {n} compatible"))?;
    }
    Ok(())
}

#[derive(Default)]
struct Files {
    source: Option<PathBuf>,
    package: Option<PathBuf>,
}

fn audit(folder: &Path, editor: Option<&str>) -> Result<Vec<Package>> {
    if !fs::symlink_metadata(folder)?.is_dir() {
        return Err("Choose a directory, not a link.".into());
    }
    let mut files = BTreeMap::<String, Files>::new();
    for (i, entry) in fs::read_dir(folder)?.enumerate() {
        if i >= MAX_ENTRIES {
            return Err("Split the folder into at most 1,024 entries per check.".into());
        }
        let entry = entry?;
        let path = entry.path();
        let Some(ext) = path.extension().and_then(|s| s.to_str()) else { continue };
        if !ext.eq_ignore_ascii_case("json") && !ext.eq_ignore_ascii_case("craftplugin") {
            continue;
        }
        if !matches!(ext, "json" | "craftplugin") {
            return Err(format!("Use a lowercase extension for {:?}.", entry.file_name()).into());
        }
        let name = path.file_stem().and_then(|s| s.to_str()).ok_or("Use UTF-8 package names.")?;
        let paths = files.entry(name.to_owned()).or_default();
        match ext {
            "json" => paths.source = Some(path),
            _ => paths.package = Some(path),
        }
        if files.len() > MAX_PAIRS {
            return Err("Check at most 256 pairs per folder.".into());
        }
    }
    if files.is_empty() {
        return Err("No recipe and package pairs found. Choose a folder containing .json and .craftplugin files.".into());
    }
    let mut packages = Vec::with_capacity(files.len());
    let mut seen = BTreeMap::new();
    let mut names = BTreeSet::new();
    for (name, files) in files {
        if !names.insert(name.to_lowercase()) {
            return Err(format!("Rename {name:?} to avoid case-only filename collisions.").into());
        }
        let src = files.source.ok_or_else(|| format!("Missing editable source for {name:?}."))?;
        let file = files.package.ok_or_else(|| format!("Missing package for {name:?}. Pack the JSON first."))?;
        let source = bounded(&src, MAX_PACKAGE_BYTES)?;
        let bytes = bounded(&file, MAX_PACKAGE_BYTES)?;
        let (review, offer, api) = pair::review(&source, &bytes).map_err(|e| format!("{name:?}: {e}"))?;
        let choices = offer.destinations();
        if let Some(target) = editor {
            pair::destination(&choices, target).map_err(|e| format!("{name:?}: {e}"))?;
        }
        let mut destinations = Vec::new();
        for target in choices.into_iter().filter(|d| d.compatible.is_ok()) {
            review.offer_for(target.adapter)?;
            destinations.push(Target { editor: target.editor, menu: target.menu, selection: target.selection });
        }
        if destinations.is_empty() {
            return Err(format!("No supported editor for {name:?}.").into());
        }
        let status = offer.status;
        if let Some(first) = seen.insert((status.id.clone(), status.version), name.clone()) {
            return Err(format!("Duplicate ID and version in {first:?} and {name:?}. Keep one build or change the recipe version.").into());
        }
        packages.push(Package {
            name,
            id: status.id,
            version: status.version,
            api,
            operation: offer.settings.operation().name(),
            permission: offer.permission,
            sha256: status.digest,
            source_sha256: super::project::hash(&source),
            destinations,
        });
    }
    Ok(packages)
}
