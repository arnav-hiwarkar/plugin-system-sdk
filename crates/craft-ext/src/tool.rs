//! Author typed tools offline. Inspection never requests an editor grant.
use crate::pair::{publish_pair, read, write};
use craft_plugin_review::{
    Review,
    field::{cues::OnsetControls, frames::Wipe},
    library::Descriptor,
    tool::{Command, MAX_BYTES, SCHEMA_ID, Tool},
};
use std::path::Path;

pub const USAGE: &str = "craft-ext tool new <audio|matte|rig|bodies|wipe|markers> --id <owned-id> | tool pack <tool.json> [--output <new.craftplugin>] | tool verify <tool.json> <package.craftplugin> | tool inspect <package.craftplugin>";

fn starter(kind: &str, id: &str) -> Result<Tool, String> {
    let (title, command) = match kind.to_ascii_lowercase().as_str() {
        "audio" => {
            let voice = Tool::read(include_bytes!("../../../examples/tools/VoiceLift.json"))?;
            if !matches!(&voice.command, Command::Audio(_)) {
                return Err("Voice Lift must contain an audio chain.".into());
            }
            return Ok(Tool { id: id.into(), ..voice });
        }
        "matte" => ("Layer Matte", Command::Matte(Default::default())),
        "rig" => ("Two Segment Rig", Command::Rig(Default::default())),
        "bodies" => ("Falling Shapes", Command::Bodies(Default::default())),
        "wipe" => ("Soft Wipe", Command::Wipe(Wipe { softness: 0.15, slant: 0.2, reverse: false })),
        "markers" => ("Attack Markers", Command::Markers(OnsetControls { threshold: 0.25, spacing_ms: 150 })),
        _ => return Err(USAGE.into()),
    };
    Ok(Tool { schema: SCHEMA_ID.into(), id: id.into(), version: [1, 0, 0], title: title.into(), command })
}

fn read_source(path: &Path) -> Result<Vec<u8>, String> {
    crate::bounded(path, MAX_BYTES).map_err(|e| e.to_string())
}

fn source(tool: &Tool) -> Result<Vec<u8>, String> {
    tool.validate()?;
    let mut bytes = serde_json::to_vec_pretty(tool).map_err(|e| e.to_string())?;
    bytes.push(b'\n');
    if Tool::read(&bytes)? != *tool {
        return Err("The editable tool did not round-trip.".into());
    }
    Ok(bytes)
}

fn inspect(package: &[u8]) -> Result<Descriptor, String> {
    let mut review = Review::default();
    if review.import(package)?.schema != SCHEMA_ID {
        return Err("Expected a tool package. Use craft-ext inspect for other packages.".into());
    }
    review.descriptor()
}

fn summary(d: &Descriptor) -> String {
    let [major, minor, patch] = d.status.version;
    format!(
        "{:?} · {} {major}.{minor}.{patch} · {} · Off\n{} · {}\n{}\nSHA-256  {}",
        d.title, d.status.id, d.status.schema, d.operation, d.permission, d.detail, d.status.digest
    )
}

pub fn verify(json: &Path, package: &Path) -> Result<Descriptor, String> {
    let tool = Tool::read(&read_source(json)?)?;
    let bytes = read(package)?;
    if tool.pack()? != bytes {
        return Err("This JSON builds a different tool. Repack it or choose its matching package.".into());
    }
    inspect(&bytes)
}

/// Save a validated editable tool and its exact package without replacing either file.
pub fn save(folder: &Path, tool: &Tool) -> Result<String, String> {
    let bytes = source(tool)?;
    let package = tool.pack()?;
    let report = inspect(&package)?;
    let paths = publish_pair(folder, &tool.id, &bytes, &package).map_err(|e| e.to_string())?;
    Ok(format!("{paths}\n{}", summary(&report)))
}

fn pack(json: &Path, output: Option<&Path>) -> Result<String, String> {
    let source = read_source(json)?;
    let tool = Tool::read(&source)?;
    let package = tool.pack()?;
    let report = inspect(&package)?;
    let name = format!("{}.craftplugin", tool.id);
    let binary = output.unwrap_or_else(|| Path::new(&name));
    write(binary, &package)?;
    if read_source(json)? != source {
        return Err("The tool source changed during export. Verify the saved package before use.".into());
    }
    Ok(format!("Saved {}\n{}", binary.display(), summary(&report)))
}

pub fn command(args: &[&str]) -> Result<String, String> {
    match args {
        ["--help" | "-h"] => Ok(USAGE.into()),
        ["new", kind, "--id", id] => {
            let bytes = source(&starter(kind, id)?)?;
            let file = format!("{id}.json");
            write(Path::new(&file), &bytes)?;
            Ok(format!("Edit {file}, then run craft-ext tool pack {file}"))
        }
        ["pack", json] => pack(Path::new(json), None),
        ["pack", json, "--output", output] => pack(Path::new(json), Some(Path::new(output))),
        ["verify", json, package] => Ok(format!("Verified\n{}", summary(&verify(Path::new(json), Path::new(package))?))),
        ["inspect", package] => Ok(summary(&inspect(&read(Path::new(package))?)?)),
        _ => Err(USAGE.into()),
    }
}
