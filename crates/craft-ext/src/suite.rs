//! Assemble native packages without enabling or rewriting the entries.
use craft_ext_core::version::Version;
use craft_plugin_review::{Review, library::Descriptor, suite::Suite};
use serde::Serialize;
use std::{fmt::Write, path::Path};

pub const USAGE: &str =
    "craft-ext suite pack <owned-id> <title> <new.craftplugin> <member.craftplugin>... [--version x.y.z] | craft-ext suite inspect <path> [--json]";

/// Load one single-entry package for the suite builder.
pub fn member(path: &Path) -> Result<Vec<u8>, String> {
    let bytes = crate::pair::read(path)?;
    Review::default().import(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(bytes)
}

/// Validate before publishing. Even an identical existing file is refused.
pub fn save(path: &Path, bytes: &[u8]) -> Result<String, String> {
    if path.extension().and_then(|s| s.to_str()) != Some("craftplugin") {
        return Err("Choose a new .craftplugin file for the suite.".into());
    }
    let digest = Suite::read(bytes)?.digest;
    crate::publish_with(path, bytes, crate::Destination::New).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(digest)
}

fn pack(id: &str, title: &str, output: &str, args: &[&str]) -> Result<String, String> {
    let mut version = None;
    let mut paths = Vec::new();
    let mut args = args.iter().copied();
    while let Some(arg) = args.next() {
        match arg {
            "--version" if version.is_none() => {
                let v = Version::parse(args.next().ok_or(USAGE)?).map_err(|e| e.to_string())?;
                version = Some([v.major, v.minor, v.patch]);
            }
            path if !path.starts_with("--") && paths.len() < 16 => paths.push(Path::new(path)),
            _ => return Err(format!("Supply 2 to 16 members and at most one version. {USAGE}")),
        }
    }
    if paths.len() < 2 {
        return Err(format!("Supply at least two members. {USAGE}"));
    }
    let members = paths.into_iter().map(member).collect::<Result<Vec<_>, _>>()?;
    let bytes = Suite::build(id, title, version.unwrap_or([1, 0, 0]), &members)?;
    let digest = save(Path::new(output), &bytes)?;
    Ok(format!("Saved {output} — {} entries, all Off — {digest}", members.len()))
}

#[derive(Serialize)]
struct Report<'a> {
    schema: &'static str,
    id: &'a str,
    title: &'a str,
    version: [u32; 3],
    digest: &'a str,
    entries: &'a [Descriptor],
}

fn inspect(path: &str, json: bool) -> Result<String, String> {
    let suite = Suite::open(Path::new(path))?;
    if json {
        return serde_json::to_string_pretty(&Report {
            schema: "craft.suite.inspect.1",
            id: &suite.id,
            title: &suite.title,
            version: suite.version,
            digest: &suite.digest,
            entries: suite.entries(),
        })
        .map_err(|e| e.to_string());
    }
    let [major, minor, patch] = suite.version;
    let mut text = format!("{} ({}) {major}.{minor}.{patch} — {} entries — {}", suite.title, suite.id, suite.entries().len(), suite.digest);
    for entry in suite.entries() {
        let status = &entry.status;
        let [a, b, c] = status.version;
        write!(
            text,
            "\nOff — {} ({}) {a}.{b}.{c} — {}\n  {} — {}\n  {}",
            entry.title, status.id, status.digest, entry.operation, entry.permission, entry.detail
        )
        .map_err(|e| e.to_string())?;
        for target in &entry.targets {
            write!(text, "\n  {:?} / {} — {}", target.host, target.menu, target.refusal.as_deref().unwrap_or(&target.selection))
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(text)
}

pub fn command(args: &[&str]) -> Result<String, String> {
    match args {
        ["pack", id, title, output, rest @ ..] => pack(id, title, output, rest),
        ["inspect", path] => inspect(path, false),
        ["inspect", path, "--json"] => inspect(path, true),
        ["--help" | "-h"] => Ok(USAGE.into()),
        _ => Err(USAGE.into()),
    }
}
