//! Author typed tools offline. Inspection never requests an editor grant.
pub mod compose;
use crate::pair::{publish_pair, read, write};
use craft_plugin_review::{
    Review,
    library::{Descriptor, Target},
    tool::{Command, MAX_BYTES, SCHEMA_ID, Tool},
};
use std::path::Path;

/// Keys are stable across changes to example titles and package IDs.
pub struct Preset {
    pub key: &'static str,
    pub example: &'static str,
    bytes: &'static [u8],
    accepts: fn(&Command) -> bool,
}

impl Preset {
    pub fn load(&self) -> Result<Tool, String> {
        let tool = Tool::read(self.bytes)?;
        if !(self.accepts)(&tool.command) {
            return Err(format!("{} does not contain the expected {} operation.", self.example, self.key));
        }
        Ok(tool)
    }
}

macro_rules! presets {
    ($($key:literal => $file:literal, $command:pat,)+) => {
        pub const PRESETS: &[Preset] = &[$(Preset {
            key: $key,
            example: $file,
            bytes: include_bytes!(concat!("../../../examples/tools/", $file, ".json")),
            accepts: |command| matches!(command, $command),
        },)+];
        pub const USAGE: &str = concat!(
            "craft-ext tool new <kind> --id <owned-id> | tool pack <tool.json> [--output <new.craftplugin>] | tool verify <tool.json> <package.craftplugin> | tool inspect <package.craftplugin>",
            "\nKinds: tile-motion", $(" ", $key,)+
        );
    };
}

presets! {
    "inspect" => "CleanSlate", Command::Inspect(_),
    "remove-marker" => "ClearCue", Command::RemoveMarker { .. },
    "remove-empty" => "ClearDraft", Command::RemoveEmptyLayer { .. },
    "audio" => "VoiceLift", Command::Audio(_),
    "cutnotes" => "JoinNotes", Command::CutNotes { .. },
    "quiet" => "SilenceLift", Command::Quiet(_),
    "emitter" => "Crosswind", Command::Emitter(_),
    "matte" => "BrightPlate", Command::Matte(_),
    "retouch" => "ToneSplit", Command::Retouch(_),
    "stroke" => "SoftWeave", Command::Stroke { .. },
    "curves" => "WarmPrint", Command::Curves(_),
    "curvestack" => "SplitPrint", Command::CurveStack(_),
    "place" => "PlacePrint", Command::Place { .. },
    "fusion" => "DayWindow", Command::Fusion(_),
    "notes" => "SendNotes", Command::ReviewNotes { .. },
    "duplicate" => "BranchScene", Command::Duplicate { .. },
    "clonekeys" => "RepeatKeys", Command::CloneKeys { .. },
    "finish" => "SoftProof", Command::Finish(_),
    "develop" => "ProtectSkies", Command::Develop(_),
    "spectrum" => "RoomTone", Command::Spectrum(_),
    "lighting" => "StudioRim", Command::Lighting { .. },
    "reveal" => "InkSpread", Command::Reveal(_),
    "match" => "BorrowLight", Command::Match(_),
    "beats" => "MeasureLine", Command::Beats(_),
    "flow" => "HalfStep", Command::Flow(_),
    "filter" => "GreenRoom", Command::Filter(_),
    "mix" => "ScreenPair", Command::Mix(_),
    "guides" => "GridLines", Command::Guides(_),
    "shake" => "HandheldShift", Command::Shake(_),
    "delivery" => "ReviewMovie", Command::Delivery(_),
    "pattern" => "MintIslands", Command::Pattern(_),
    "surface" => "TidalPlane", Command::Surface(_),
    "rig" => "ReachArm", Command::Rig(_),
    "bodies" => "BlockFall", Command::Bodies(_),
    "wipe" => "WindowSweep", Command::Wipe(_),
    "restore" => "DustGuard", Command::Restore(_),
    "picture" => "ProofFrame", Command::Picture(_),
    "markers" => "Downstroke", Command::Markers(_),
    "captions" => "HarborTitles", Command::Captions { .. },
    "art" => "RibbonTransfer", Command::Art { .. },
    "track" => "PinFollow", Command::Track { .. },
}

pub fn starter(kind: &str, id: &str) -> Result<Tool, String> {
    if kind.eq_ignore_ascii_case("tile-motion") {
        let mut tool = starter("pattern", id)?;
        let Command::Pattern(pattern) = tool.command else {
            return Err("Missing pattern template.".into());
        };
        tool.title = "Looping Texture".into();
        tool.command = Command::TileMotion(craft_plugin_review::field::pattern::Motion { pattern, period: [256, 256], frames: 120, travel: [1, 0] });
        tool.validate()?;
        return Ok(tool);
    }
    let preset = PRESETS.iter().find(|p| p.key.eq_ignore_ascii_case(kind)).ok_or(USAGE)?;
    let tool = Tool { id: id.into(), ..preset.load()? };
    tool.validate()?;
    Ok(tool)
}

fn read_source(path: &Path) -> Result<Vec<u8>, String> {
    crate::bounded(path, MAX_BYTES).map_err(|e| e.to_string())
}

/// Editable draft for CLI and Studio. Formatting must never shrink the allowed tool budget.
pub fn draft_text(tool: &Tool) -> Result<String, String> {
    let pretty = serde_json::to_string_pretty(tool).map_err(|e| e.to_string())?;
    if pretty.len() <= MAX_BYTES { Ok(pretty) } else { serde_json::to_string(tool).map_err(|e| e.to_string()) }
}

fn source(tool: &Tool) -> Result<Vec<u8>, String> {
    tool.validate()?;
    let mut bytes = draft_text(tool)?.into_bytes();
    if bytes.len() < MAX_BYTES {
        bytes.push(b'\n');
    }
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

/// Report the reviewed route without implying that an editor granted access.
pub fn target_line(target: &Target) -> String {
    match &target.refusal {
        Some(reason) => format!("{:?} · Unavailable · {reason}", target.host),
        None => format!("{:?} · {} · {}", target.host, target.menu, target.selection),
    }
}

fn summary(d: &Descriptor) -> String {
    let [major, minor, patch] = d.status.version;
    let mut report = format!(
        "{:?} · {} {major}.{minor}.{patch} · {} · Off\n{} · {}\n{}\nSHA-256  {}",
        d.title, d.status.id, d.status.schema, d.operation, d.permission, d.detail, d.status.digest
    );
    for target in &d.targets {
        report.push('\n');
        report.push_str(&target_line(target));
    }
    report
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
