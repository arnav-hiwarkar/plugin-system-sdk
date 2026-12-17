//! Private, verified staging in a trusted local directory selected by the host.
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

const CHUNK: usize = 64 * 1024;

/// One chosen filename and its original directory. Capture at picker completion,
/// retain through confirmation and stage only after the host authorizes writing.
#[derive(Clone, Debug)]
pub struct Destination {
    path: PathBuf,
    canonical_parent: PathBuf,
    original: fs::Metadata,
    // Pin the original directory against inode reuse while the decision is pending.
    #[cfg(unix)]
    _directory: std::sync::Arc<File>,
}

const MOVED: &str = "The output folder changed or is unavailable. Choose the destination again.";

impl Destination {
    pub fn capture(path: &Path) -> Result<Self, String> {
        if !path.is_absolute() || path.file_name().is_none() {
            return Err("Choose an absolute output filename.".into());
        }
        let parent = path.parent().ok_or(MOVED)?;
        let canonical_parent = parent.canonicalize().map_err(|_| MOVED)?;
        #[cfg(unix)]
        let directory = File::open(&canonical_parent).map_err(|_| MOVED)?;
        #[cfg(unix)]
        let original = directory.metadata().map_err(|_| MOVED)?;
        #[cfg(not(unix))]
        let original = fs::metadata(&canonical_parent).map_err(|_| MOVED)?;
        let chosen = Self {
            path: path.to_owned(),
            canonical_parent,
            original,
            #[cfg(unix)]
            _directory: std::sync::Arc::new(directory),
        };
        chosen.check()?;
        Ok(chosen)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn check(&self) -> Result<(), String> {
        let parent = self.path.parent().ok_or(MOVED)?;
        let current = fs::metadata(parent).map_err(|_| MOVED)?;
        if !current.is_dir() || !same_file(&self.original, &current) || parent.canonicalize().map_err(|_| MOVED)? != self.canonical_parent {
            return Err(MOVED.into());
        }
        Ok(())
    }

    pub fn stage(&self, bytes: &[u8], mut check: impl FnMut() -> Result<(), String>) -> Result<StagedFile, String> {
        check()?;
        self.check()?;
        StagedFile::write(self.clone(), bytes, check)
    }
}

pub struct StagedFile {
    destination: Destination,
    stage: Stage,
    written: fs::Metadata,
}

impl StagedFile {
    /// Stage bounded host data after the user has chosen a trusted local destination.
    /// The caller enforces its byte limit and must recheck the live approval before publication.
    pub fn prepare(target: &Path, bytes: &[u8], mut check: impl FnMut() -> Result<(), String>) -> Result<Self, String> {
        check()?;
        let destination = Destination::capture(target)?;
        Self::write(destination, bytes, check)
    }

    fn write(destination: Destination, bytes: &[u8], mut check: impl FnMut() -> Result<(), String>) -> Result<Self, String> {
        let mut stage = Stage::create(destination.path()).map_err(|e| e.to_string())?;
        let file = &mut stage.file;
        for chunk in bytes.chunks(CHUNK) {
            check()?;
            file.write_all(chunk).map_err(|e| e.to_string())?;
        }
        file.sync_all().map_err(|e| e.to_string())?;
        let written = file.metadata().map_err(|e| e.to_string())?;
        if written.len() != bytes.len() as u64 {
            return Err(CHANGED.into());
        }
        file.rewind().map_err(|e| e.to_string())?;
        let mut scratch = vec![0; CHUNK];
        for expected in bytes.chunks(CHUNK) {
            check()?;
            file.read_exact(&mut scratch[..expected.len()]).map_err(|e| e.to_string())?;
            if &scratch[..expected.len()] != expected {
                return Err(CHANGED.into());
            }
        }
        check()?;
        destination.check()?;
        Ok(Self { stage, written, destination })
    }
    /// Publish only at an absent destination. Dropping without publishing abandons the write.
    pub fn publish(self) -> Result<(), String> {
        let current = self.stage.current().ok_or(CHANGED)?;
        if !unchanged(&self.written, &current) {
            return Err(CHANGED.into());
        }
        self.destination.check()?;
        fs::hard_link(&self.stage.path, self.destination.path()).map_err(|e| format!("Cannot publish a new file. {e}"))
    }
    #[cfg(test)]
    pub(crate) fn temporary(&self) -> &Path {
        &self.stage.path
    }
}

const CHANGED: &str = "The staged file changed. Preview again.";

struct Stage {
    path: PathBuf,
    file: File,
}

#[cfg(unix)]
pub(crate) fn same_file(a: &fs::Metadata, b: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    (a.dev(), a.ino()) == (b.dev(), b.ino())
}

#[cfg(not(unix))]
pub(crate) fn same_file(a: &fs::Metadata, b: &fs::Metadata) -> bool {
    matches!((a.created(), b.created()), (Ok(x), Ok(y)) if x == y)
}

pub(crate) fn unchanged(a: &fs::Metadata, b: &fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if (a.ctime(), a.ctime_nsec()) != (b.ctime(), b.ctime_nsec()) || b.nlink() != 1 {
            return false;
        }
    }
    a.len() == b.len() && matches!((a.modified(), b.modified()), (Ok(x), Ok(y)) if x == y)
}

impl Stage {
    fn current(&self) -> Option<fs::Metadata> {
        let entry = fs::symlink_metadata(&self.path).ok()?;
        (entry.is_file() && same_file(&self.file.metadata().ok()?, &entry)).then_some(entry)
    }

    fn create(target: &Path) -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let mut options = OpenOptions::new();
        options.read(true).write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        for _ in 0..32 {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = target.with_file_name(format!(".craft-output-{}-{id}.tmp", std::process::id()));
            match options.open(&path) {
                Ok(file) => return Ok(Self { path, file }),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        if self.current().is_some() {
            let _ = fs::remove_file(&self.path);
        }
    }
}
