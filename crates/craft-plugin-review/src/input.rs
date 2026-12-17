//! One local file chosen by the host. Capture metadata at picker completion,
//! then read only after a separate confirmation in the same live review.
use crate::output::{same_file, unchanged};
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

const MAX_BYTES: u64 = 16 * 1024 * 1024;
const CHANGED: &str = "The selected file changed or is unavailable. Choose it again.";

#[derive(Clone, Debug)]
pub struct SelectedFile {
    path: PathBuf,
    selected: fs::Metadata,
}

impl SelectedFile {
    /// Bind a regular, non-symlink file without reading its contents. The
    /// caller supplies the format ceiling, up to 16 MiB for this small-file API.
    pub fn capture(path: &Path, limit: u64) -> Result<Self, String> {
        if !path.is_absolute() || !(1..=MAX_BYTES).contains(&limit) {
            return Err("Choose an absolute local filename and a valid file size limit.".into());
        }
        let selected = fs::symlink_metadata(path).map_err(|_| CHANGED)?;
        if !selected.is_file() || selected.len() > limit || !unchanged(&selected, &selected) {
            return Err(format!("Choose a regular local file without links, up to {limit} bytes."));
        }
        Ok(Self { path: path.to_owned(), selected })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn len(&self) -> u64 {
        self.selected.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The host must still validate the decoded snapshot and review owner.
    pub fn read(&self) -> Result<Vec<u8>, String> {
        let verify = |entry: std::io::Result<fs::Metadata>| {
            entry.is_ok_and(|m| m.is_file() && same_file(&self.selected, &m) && unchanged(&self.selected, &m)).then_some(()).ok_or(CHANGED)
        };
        verify(fs::symlink_metadata(&self.path))?;
        let file = File::open(&self.path).map_err(|_| CHANGED)?;
        verify(file.metadata())?;
        let mut bytes = Vec::with_capacity(self.len() as usize + 1);
        (&file).take(self.len() + 1).read_to_end(&mut bytes).map_err(|_| CHANGED)?;
        if bytes.len() as u64 != self.len() {
            return Err(CHANGED.into());
        }
        verify(file.metadata())?;
        verify(fs::symlink_metadata(&self.path))?;
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_replaced_or_enlarged_input_before_reading() {
        let root = std::env::temp_dir().join(format!("craft-input-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let path = root.join("chosen");
        fs::write(&path, b"one").unwrap();
        assert!(SelectedFile::capture(&path, 2).is_err());
        let first = SelectedFile::capture(&path, 3).unwrap();
        assert_eq!(first.read().unwrap(), b"one");
        fs::rename(&path, root.join("prior")).unwrap();
        fs::write(&path, b"two").unwrap();
        #[cfg(unix)]
        assert!(first.read().is_err());
        let second = SelectedFile::capture(&path, 3).unwrap();
        fs::write(&path, b"longer").unwrap();
        assert!(second.read().is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
