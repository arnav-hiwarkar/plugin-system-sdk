//! Private, verified staging in a trusted local directory selected by the host.
use std::{
    fs::{self, File},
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
    directory: std::sync::Arc<File>,
}

const MOVED: &str = "The output folder changed or is unavailable. Choose the destination again.";

impl Destination {
    pub fn capture(path: &Path) -> Result<Self, String> {
        // Path::file_name normalizes a trailing separator or "/.". Never
        // publish to a shortened path that differs from the displayed choice.
        if !path.is_absolute() || !path.file_name().is_some_and(|name| path.as_os_str().as_encoded_bytes().ends_with(name.as_encoded_bytes())) {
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
            directory: std::sync::Arc::new(directory),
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
        let mut stage = Stage::create(&destination).map_err(|e| e.to_string())?;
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
        self.stage.link(self.destination.path()).map_err(|e| format!("Cannot publish a new file. {e}"))
    }
    #[cfg(test)]
    pub(crate) fn temporary(&self) -> &Path {
        &self.stage.path
    }
}

const CHANGED: &str = "The staged file changed. Preview again.";

struct Stage {
    path: PathBuf,
    #[cfg(unix)]
    directory: std::sync::Arc<File>,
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
    if std::os::unix::fs::MetadataExt::nlink(b) != 1 {
        return false;
    }
    same_revision(a, b)
}

// Managed package copies intentionally use multiple names for one file.
// A link count change *during* a read still invalidates the snapshot.
pub(crate) fn same_revision(a: &fs::Metadata, b: &fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if (a.ctime(), a.ctime_nsec(), a.nlink()) != (b.ctime(), b.ctime_nsec(), b.nlink()) {
            return false;
        }
    }
    a.len() == b.len() && matches!((a.modified(), b.modified()), (Ok(x), Ok(y)) if x == y)
}

impl Stage {
    // Retain the chosen directory through Drop. The original name may
    // disappear or name an unrelated folder while a worker is running.
    #[cfg(unix)]
    fn current(&self) -> Option<fs::Metadata> {
        use rustix::fs::{AtFlags, fstat, statat};
        let entry = statat(&*self.directory, self.path.file_name()?, AtFlags::SYMLINK_NOFOLLOW).ok()?;
        let file = fstat(&self.file).ok()?;
        if (file.st_dev, file.st_ino) != (entry.st_dev, entry.st_ino) {
            return None;
        }
        self.file.metadata().ok()
    }

    #[cfg(not(unix))]
    fn current(&self) -> Option<fs::Metadata> {
        let entry = fs::symlink_metadata(&self.path).ok()?;
        (entry.is_file() && same_file(&self.file.metadata().ok()?, &entry)).then_some(entry)
    }

    fn create(destination: &Destination) -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        for _ in 0..32 {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let name = format!(".craft-output-{}-{id}.tmp", std::process::id());
            let path = destination.path().with_file_name(&name);
            #[cfg(unix)]
            let result: io::Result<File> = {
                use rustix::fs::{Mode, OFlags, openat};
                let flags = OFlags::RDWR | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC | OFlags::NOFOLLOW;
                openat(&*destination.directory, name.as_str(), flags, Mode::RUSR | Mode::WUSR).map(File::from).map_err(io::Error::from)
            };
            #[cfg(not(unix))]
            let result = fs::OpenOptions::new().read(true).write(true).create_new(true).open(&path);
            match result {
                Ok(file) => {
                    return Ok(Self {
                        path,
                        file,
                        #[cfg(unix)]
                        directory: destination.directory.clone(),
                    });
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }

    #[cfg(unix)]
    fn link(&self, target: &Path) -> io::Result<()> {
        use rustix::fs::{AtFlags, linkat};
        let source = self.path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
        let name = target.file_name().ok_or(io::ErrorKind::InvalidInput)?;
        linkat(&*self.directory, source, &*self.directory, name, AtFlags::empty()).map_err(io::Error::from)
    }

    #[cfg(not(unix))]
    fn link(&self, target: &Path) -> io::Result<()> {
        fs::hard_link(&self.path, target)
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        if self.current().is_none() {
            return;
        }
        #[cfg(unix)]
        if let Some(name) = self.path.file_name() {
            let _ = rustix::fs::unlinkat(&*self.directory, name, rustix::fs::AtFlags::empty());
        }
        #[cfg(not(unix))]
        let _ = fs::remove_file(&self.path);
    }
}
