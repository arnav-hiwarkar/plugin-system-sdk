pub mod bake;
pub mod card;
pub mod pair;
pub mod profile;
pub mod suite;
pub mod tool;

use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::Path,
};
use tempfile::NamedTempFile;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub fn bounded(path: &Path, limit: usize) -> Result<Vec<u8>> {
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

pub fn publish(path: &Path, bytes: &[u8], replace: bool) -> Result<()> {
    publish_with(path, bytes, if replace { Destination::Replace } else { Destination::AllowIdentical })
}

enum Destination {
    New,
    AllowIdentical,
    Replace,
}

fn publish_with(path: &Path, bytes: &[u8], destination: Destination) -> Result<()> {
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut temp = NamedTempFile::new_in(dir)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    if bounded(temp.path(), bytes.len())? != bytes {
        return Err("Copy verification failed. Check the destination.".into());
    }
    if matches!(destination, Destination::Replace) {
        temp.persist(path)?;
    } else if let Err(e) = temp.persist_noclobber(path)
        && (matches!(destination, Destination::New) || e.error.kind() != io::ErrorKind::AlreadyExists || bounded(path, bytes.len())? != bytes)
    {
        return Err("Output unavailable or different. Choose a clean destination.".into());
    }
    sync_dir(dir)
}

pub fn sync_dir(dir: &Path) -> Result<()> {
    #[cfg(unix)]
    File::open(dir)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}
