//! Read-only compatibility report. The review library owns host policy.
use super::{Result, line};
use craft_plugin_review::{
    Review,
    glow::MAX_PACKAGE_BYTES,
    library::{Descriptor, Host, Route},
    suite::Suite,
};
use serde::Serialize;
use std::{collections::BTreeMap, path::Path};

pub const USAGE: &str = "craft-ext compatibility <file> --for effectcraft|filmcraft|photocraft [--limit <capability>=<version>]... [--json]";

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
    #[serde(flatten)]
    decision: Decision,
}

type Limits = BTreeMap<String, u16>;

fn check<'a>(descriptor: &'a Descriptor, host: Host, limits: &Limits) -> Entry<'a> {
    let target = descriptor.targets.iter().find(|t| t.host == host);
    let decision = match descriptor.compatibility(host, limits) {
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
        decision,
    }
}

fn report(package: Package<'_>, descriptors: &[Descriptor], host: Host, limits: &Limits, json: bool) -> Result<()> {
    let entries: Vec<_> = descriptors.iter().map(|d| check(d, host, limits)).collect();
    if json {
        return line(&serde_json::to_string_pretty(&serde_json::json!({
            "schema": "craft.compatibility.1", "host": host, "limits": limits, "package": package, "entries": entries
        }))?);
    }
    let [a, b, c] = package.version;
    line(&format!("{host:?} · {} ({}) {a}.{b}.{c} · {} · all Off", package.title, package.id, package.digest))?;
    for (name, cap) in limits {
        line(&format!("  Simulated limit {name}={cap}"))?;
    }
    for entry in entries {
        let d = entry.descriptor;
        let [a, b, c] = d.status.version;
        line(&format!("{} ({}) {a}.{b}.{c} · {} · {}", d.title, d.status.id, d.operation, d.status.digest))?;
        line(&format!("  Requirements · {}", entry.requirements))?;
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

pub fn run(args: &[&str]) -> Result<()> {
    if matches!(args, ["--help" | "-h"]) {
        return line(USAGE);
    }
    let (args, json) = match args {
        [rest @ .., "--json"] => (rest, true),
        _ => (args, false),
    };
    let [file, "--for", editor, rest @ ..] = args else { return Err(USAGE.into()) };
    let host = match *editor {
        "effectcraft" => Host::EffectCraft,
        "filmcraft" => Host::FilmCraft,
        "photocraft" => Host::PhotoCraft,
        _ => return Err(USAGE.into()),
    };
    let limits = parse_limits(rest)?;
    let bytes = craft_ext::bounded(Path::new(file), MAX_PACKAGE_BYTES)?;
    match Suite::read(&bytes) {
        Ok(suite) => {
            let package = Package { id: &suite.id, title: &suite.title, version: suite.version, digest: &suite.digest };
            report(package, suite.entries(), host, &limits, json)
        }
        Err(suite_error) => {
            let mut review = Review::default();
            let status = review.import(&bytes).map_err(|e| format!("Cannot inspect {file}. Single package: {e} Suite: {suite_error}"))?;
            let descriptor = review.descriptor()?;
            let package = Package { id: &status.id, title: &descriptor.title, version: status.version, digest: &status.digest };
            report(package, std::slice::from_ref(&descriptor), host, &limits, json)
        }
    }
}
