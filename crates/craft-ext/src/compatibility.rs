//! Read-only compatibility report. The review library owns host policy.
use super::{Result, line};
use craft_plugin_review::{
    Review,
    contract::{EditingReport, MAX_PROFILE_BYTES, Profile},
    glow::MAX_PACKAGE_BYTES,
    library::{Descriptor, Host, Route},
    suite::Suite,
};
use serde::Serialize;
use std::{collections::BTreeMap, path::Path};

pub const CAPABILITIES_USAGE: &str = "craft-ext capabilities --for effectcraft|filmcraft|photocraft [--json]";
pub const USAGE: &str =
    "craft-ext compatibility <file> --for effectcraft|filmcraft|photocraft [--profile <file>] [--limit <capability>=<version>]... [--json]";

#[derive(Serialize)]
struct Package<'a> {
    id: &'a str,
    title: &'a str,
    version: [u32; 3],
    digest: &'a str,
}

#[derive(Serialize)]
#[serde(tag = "decision", rename_all = "lowercase")]
enum Decision {
    Compatible,
    Fallback { notices: Vec<String> },
    Refused { reason: String },
}

#[derive(Serialize)]
struct Entry<'a> {
    descriptor: &'a Descriptor,
    role: Option<Route>,
    menu: Option<&'a str>,
    selection: Option<&'a str>,
    requirements: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    editing: Option<EditingReport>,
    #[serde(flatten)]
    decision: Decision,
}

type Limits = BTreeMap<String, u16>;

fn check<'a>(descriptor: &'a Descriptor, host: Host, profile: Option<&Profile>, limits: &Limits) -> Entry<'a> {
    let target = descriptor.targets.iter().find(|t| t.host == host);
    let result = match profile {
        Some(profile) => descriptor.compatibility_with(profile, limits),
        None => descriptor.compatibility(host, limits),
    };
    let decision = match result {
        Ok(notices) if notices.is_empty() => Decision::Compatible,
        Ok(notices) => Decision::Fallback { notices },
        Err(reason) => Decision::Refused { reason },
    };
    Entry {
        descriptor,
        role: target.map(|t| t.route),
        menu: target.map(|t| t.menu.as_str()),
        selection: target.map(|t| t.selection.as_str()),
        requirements: descriptor.contract.summary(),
        editing: match profile {
            Some(profile) => descriptor.editing_with(profile, limits),
            None => descriptor.editing(host, limits),
        },
        decision,
    }
}

fn report(package: Package<'_>, descriptors: &[Descriptor], host: Host, profile: Option<&Profile>, limits: &Limits, json: bool) -> Result<()> {
    let entries: Vec<_> = descriptors.iter().map(|d| check(d, host, profile, limits)).collect();
    if json {
        let mut report = serde_json::json!({
            "schema": "craft.compatibility.1", "host": host, "limits": limits, "package": package, "entries": entries
        });
        if let Some(profile) = profile {
            report["profile"] = serde_json::to_value(profile)?;
        }
        return line(&serde_json::to_string_pretty(&report)?);
    }
    let [a, b, c] = package.version;
    line(&format!("{host:?} · {} ({}) {a}.{b}.{c} · {} · all Off", package.title, package.id, package.digest))?;
    if let Some(profile) = profile {
        let [major, minor] = profile.recipe_api;
        line(&format!("  Saved profile · recipe API {major}.{minor} · {} capabilities", profile.capabilities.len()))?;
    }
    for (name, cap) in limits {
        line(&format!("  Simulated limit {name}={cap}"))?;
    }
    for entry in entries {
        let d = entry.descriptor;
        let [a, b, c] = d.status.version;
        line(&format!("{} ({}) {a}.{b}.{c} · {} · {}", d.title, d.status.id, d.operation, d.status.digest))?;
        line(&format!("  Requirements · {}", entry.requirements))?;
        if let Some(editing) = entry.editing {
            line(&format!("  Saved editing · {}", editing.summary()))?;
        }
        line(&format!("  Requested access · {}", d.permission))?;
        if let (Some(role), Some(menu), Some(selection)) = (entry.role, entry.menu, entry.selection) {
            line(&format!("  {role:?} · {menu} · {selection}"))?;
        } else {
            line(&format!("  No menu in {host:?}. Check the package's target editors."))?;
        }
        match entry.decision {
            Decision::Compatible => line("  Compatible")?,
            Decision::Fallback { notices } => {
                for notice in notices {
                    line(&format!("  Fallback · {notice}"))?;
                }
            }
            Decision::Refused { reason } => line(&format!("  Refused · {reason}"))?,
        }
    }
    Ok(())
}

fn parse_limits(mut args: &[&str]) -> Result<Limits> {
    let mut limits = Limits::new();
    while let ["--limit", pair, rest @ ..] = args {
        let (name, value) = pair.split_once('=').ok_or(USAGE)?;
        if name
            .split('.')
            .any(|part| part.is_empty() || !part.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-'))
            || !value.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(USAGE.into());
        }
        let version = value.parse::<u16>().map_err(|_| "Choose a capability version from 0 to 65535.")?;
        if limits.insert(name.to_owned(), version).is_some() {
            return Err(format!("Supply only one limit for {name}.").into());
        }
        args = rest;
    }
    if !args.is_empty() {
        return Err(USAGE.into());
    }
    Ok(limits)
}

fn parse_host(editor: &str) -> Result<Host> {
    match editor {
        "effectcraft" => Ok(Host::EffectCraft),
        "filmcraft" => Ok(Host::FilmCraft),
        "photocraft" => Ok(Host::PhotoCraft),
        _ => Err(format!("Unknown editor {editor:?}. Choose effectcraft, filmcraft or photocraft.").into()),
    }
}

fn output_mode<'a>(args: &'a [&'a str]) -> (&'a [&'a str], bool) {
    match args {
        [rest @ .., "--json"] => (rest, true),
        _ => (args, false),
    }
}

pub fn capabilities(args: &[&str]) -> Result<()> {
    if matches!(args, ["--help" | "-h"]) {
        return line(CAPABILITIES_USAGE);
    }
    let (args, json) = output_mode(args);
    let ["--for", editor] = args else { return Err(CAPABILITIES_USAGE.into()) };
    let host = parse_host(editor)?;
    let profile = Profile::current(host);
    if json {
        return line(&serde_json::to_string_pretty(&profile)?);
    }
    let [major, minor] = profile.recipe_api;
    line(&format!("{host:?} · built-in SDK support · recipe API {major}.{minor}"))?;
    line("GPU availability depends on the device. Use --json to save this profile.")?;
    for (name, version) in profile.capabilities {
        line(&format!("  {name}={version}"))?;
    }
    Ok(())
}

fn read_profile(file: &str, editor: &str, host: Host) -> Result<Profile> {
    let bytes = craft_ext::bounded(Path::new(file), MAX_PROFILE_BYTES)?;
    let profile =
        Profile::read(&bytes).map_err(|e| format!("Invalid profile {file}. {e} Export one with craft-ext capabilities --for {editor} --json."))?;
    if profile.host != host {
        return Err(format!("Profile {file} targets {:?}. Choose a {host:?} profile or change --for to match.", profile.host).into());
    }
    Ok(profile)
}

pub fn run(args: &[&str]) -> Result<()> {
    if matches!(args, ["--help" | "-h"]) {
        return line(USAGE);
    }
    let (args, json) = output_mode(args);
    let [file, "--for", editor, rest @ ..] = args else { return Err(USAGE.into()) };
    let host = parse_host(editor)?;
    let (profile_file, rest) = match rest {
        ["--profile", path, rest @ ..] if !path.is_empty() && !path.starts_with("--") => (Some(*path), rest),
        ["--profile", ..] => return Err("Supply a saved JSON file after --profile.".into()),
        _ => (None, rest),
    };
    let limits = parse_limits(rest)?;
    let profile = profile_file.map(|path| read_profile(path, editor, host)).transpose()?;
    let bytes = craft_ext::bounded(Path::new(file), MAX_PACKAGE_BYTES)?;
    match Suite::read(&bytes) {
        Ok(suite) => {
            let package = Package { id: &suite.id, title: &suite.title, version: suite.version, digest: &suite.digest };
            report(package, suite.entries(), host, profile.as_ref(), &limits, json)
        }
        Err(suite_error) => {
            let mut review = Review::default();
            let status = review.import(&bytes).map_err(|e| format!("Cannot inspect {file}. Single package: {e} Suite: {suite_error}"))?;
            let descriptor = review.descriptor()?;
            let package = Package { id: &status.id, title: &descriptor.title, version: status.version, digest: &status.digest };
            report(package, std::slice::from_ref(&descriptor), host, profile.as_ref(), &limits, json)
        }
    }
}
