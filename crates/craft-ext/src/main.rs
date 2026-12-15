use craft_ext_store::glow::{MAX_PACKAGE_BYTES, Package, SCHEMA_ID};
use std::{
    env,
    fs::{self, File},
    io::{self, Read, Write},
    path::Path,
    process::ExitCode,
};
use tempfile::NamedTempFile;

mod oracle;
mod project;
mod recipe;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const USAGE: &str = "Usage: craft-ext new glow --id <owned-id> | build | test --expect glow-a | pack | inspect <artifact>";
const SDK: &str = "963e59c9cb9e372cb74e9b81fb441e9a686d5294";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("BLOCKED — {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let args = env::args_os()
        .skip(1)
        .map(|s| s.into_string().map_err(|_| "Expected UTF-8 arguments. Check the path."))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["--help" | "-h"] => line(USAGE),
        ["new", "glow", "--id", id] => project::new(id),
        ["build"] => project::command(project::Command::Build),
        ["test", "--expect", "glow-a"] => project::command(project::Command::Test),
        ["pack"] => project::command(project::Command::Pack),
        ["inspect", path] => inspect(Path::new(path)),
        _ => Err(USAGE.into()),
    }
}

fn line(text: &str) -> Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "{text}")?;
    Ok(out.flush()?)
}

fn display(path: &Path) -> Result<&str> {
    path.to_str().filter(|p| !p.contains(['\n', '\r'])).ok_or_else(|| "Path cannot be printed on one line. Choose a different directory.".into())
}

fn bounded(path: &Path, limit: usize) -> Result<Vec<u8>> {
    let info = fs::symlink_metadata(path).map_err(|e| format!("Cannot read {}. Check the path. {e}", path.display()))?;
    if !info.is_file() || info.len() > limit as u64 {
        return Err(format!("Expected a regular file of at most {limit} bytes. Check {}.", path.display()).into());
    }
    let file = File::open(path)?;
    let mut data = Vec::new();
    file.take(limit as u64 + 1).read_to_end(&mut data)?;
    if data.len() != info.len() as usize {
        return Err("File changed during read. Retry with a stable file.".into());
    }
    Ok(data)
}

fn publish(path: &Path, bytes: &[u8], replace: bool) -> Result<()> {
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut temp = NamedTempFile::new_in(dir)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    if bounded(temp.path(), bytes.len())? != bytes {
        return Err("Copy verification failed. Check the destination.".into());
    }
    if replace {
        temp.persist(path)?;
    } else if let Err(e) = temp.persist_noclobber(path)
        && (e.error.kind() != io::ErrorKind::AlreadyExists || bounded(path, bytes.len())? != bytes)
    {
        return Err("Output unavailable or different. Choose a clean destination.".into());
    }
    sync_dir(dir)
}

fn sync_dir(dir: &Path) -> Result<()> {
    #[cfg(unix)]
    File::open(dir)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

fn inspect(path: &Path) -> Result<()> {
    if !path.try_exists()? {
        return Err("Artifact is missing. Check the printed path and inspect the existing file.".into());
    }
    let invalid = "Artifact is invalid. Choose an intact package and inspect it again.";
    let bytes = bounded(path, MAX_PACKAGE_BYTES).map_err(|_| invalid)?;
    let p = Package::read(&bytes, SDK).map_err(|_| invalid)?;
    let [major, minor, patch] = p.version();
    line(&format!(
        "UNBOUND — Open this package Off in Plug-ins for review. Use your successful test line.\nID {} · version {major}.{minor}.{patch} · entry glow · digest {} · SDK pin {}\nSchema {SCHEMA_ID} · Strength f32 = 1 [0,1] · threshold 0.8 white · fixed sigma 24 px · cropped Halo\nRecipe finish: {} · Current source only · no extra grants · no guest calls",
        p.id(),
        p.digest(),
        p.sdk_pin(),
        p.finishes().join(", ")
    ))
}
