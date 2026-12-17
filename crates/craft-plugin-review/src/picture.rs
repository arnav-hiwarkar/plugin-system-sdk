//! Native still export. QOI specification v1.0 (https://qoiformat.org/qoi-specification.pdf),
//! header, QOI_OP_RGB, QOI_OP_RGBA, QOI_OP_RUN and end marker.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

const MAX_PIXELS: usize = 16_777_216;
const MAX_BYTES: usize = 22 + 5 * MAX_PIXELS;
const CHUNK: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Profile {
    Srgb,
    Linear,
}

/// Settings can restrict output but never select a file or acquire pixels.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Picture {
    pub profile: Profile,
    pub max_bytes: usize,
}

pub struct Frame<'a> {
    pub width: u32,
    pub height: u32,
    pub profile: Profile,
    /// Packed top-down rows with straight alpha, already in the declared profile.
    pub rgba: &'a [u8],
}

#[derive(Debug, PartialEq, Eq)]
pub struct Receipt {
    pub destination: PathBuf,
    pub width: u32,
    pub height: u32,
    pub profile: Profile,
    pub size: usize,
    pub sha256: String,
}

pub struct Preview {
    receipt: Receipt,
    bytes: Vec<u8>,
    display: ([usize; 2], Vec<u8>),
}

fn check(cancelled: &mut impl FnMut() -> bool) -> Result<(), String> {
    if cancelled() { Err("Picture export cancelled.".into()) } else { Ok(()) }
}

impl Picture {
    pub fn validate(&self) -> Result<(), String> {
        if !(23..=MAX_BYTES).contains(&self.max_bytes) {
            return Err(format!("Choose an output limit between 23 and {MAX_BYTES} bytes."));
        }
        Ok(())
    }

    /// The host supplies both the authorized frame and the absolute native picker result.
    pub fn preview(&self, frame: Frame<'_>, destination: &Path, mut cancelled: impl FnMut() -> bool) -> Result<Preview, String> {
        check(&mut cancelled)?;
        self.validate()?;
        let Frame { width, height, profile, rgba } = frame;
        if profile != self.profile {
            return Err("Render the frame in the selected picture profile.".into());
        }
        let count = u64::from(width) * u64::from(height);
        if !(1..=MAX_PIXELS as u64).contains(&count) || rgba.len() != count as usize * 4 {
            return Err("Expected one packed RGBA8 frame of up to 16,777,216 pixels.".into());
        }
        let destination = chosen_file(destination)?;
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(self.max_bytes.min(22 + count as usize * 5)).map_err(|_| "Cannot allocate picture preview.")?;
        bytes.extend_from_slice(b"qoif");
        bytes.extend_from_slice(&width.to_be_bytes());
        bytes.extend_from_slice(&height.to_be_bytes());
        bytes.extend_from_slice(&[4, u8::from(profile == Profile::Linear)]);
        let mut previous: &[u8] = &[0, 0, 0, 255];
        let mut run = 0u8;
        for (index, pixel) in rgba.chunks_exact(4).enumerate() {
            if index % 4096 == 0 {
                check(&mut cancelled)?;
            }
            if pixel == previous {
                run += 1;
                if run < 62 && index + 1 < count as usize {
                    continue;
                }
            }
            let mut append = |chunk: &[u8]| -> Result<(), String> {
                if bytes.len() + chunk.len() + 8 > self.max_bytes {
                    return Err("Picture exceeds the selected byte limit.".into());
                }
                bytes.extend_from_slice(chunk);
                Ok(())
            };
            if run != 0 {
                append(&[0xc0 | (run - 1)])?;
                run = 0;
            }
            if pixel != previous {
                let [r, g, b, a] = [pixel[0], pixel[1], pixel[2], pixel[3]];
                if a == previous[3] {
                    append(&[0xfe, r, g, b])?;
                } else {
                    append(&[0xff, r, g, b, a])?;
                }
                previous = pixel;
            }
        }
        bytes.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 1]);
        let mut hash = Sha256::new();
        for chunk in bytes.chunks(CHUNK) {
            check(&mut cancelled)?;
            hash.update(chunk);
        }
        check(&mut cancelled)?;
        let receipt =
            Receipt { destination, width, height, profile, size: bytes.len(), sha256: hash.finalize().iter().map(|b| format!("{b:02x}")).collect() };
        let display = thumbnail(width as usize, height as usize, rgba, profile, &mut cancelled)?;
        Ok(Preview { receipt, bytes, display })
    }
}

fn thumbnail(
    width: usize,
    height: usize,
    rgba: &[u8],
    profile: Profile,
    cancelled: &mut impl FnMut() -> bool,
) -> Result<([usize; 2], Vec<u8>), String> {
    let side = width.max(height);
    let size = [width, height].map(|n| (n * side.min(720) / side).max(1));
    let [w, h] = size;
    let table: [u8; 256] = std::array::from_fn(|i| {
        if profile == Profile::Srgb {
            return i as u8;
        }
        let x = i as f32 / 255.;
        let v = if x <= 0.0031308 { 12.92 * x } else { 1.055 * x.powf(1. / 2.4) - 0.055 };
        (v * 255.).round() as u8
    });
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        check(cancelled)?;
        let row = ((2 * y + 1) as u64 * height as u64 / (2 * h) as u64) as usize * width;
        for x in 0..w {
            let column = ((2 * x + 1) as u64 * width as u64 / (2 * w) as u64) as usize;
            let i = 4 * (row + column);
            out.extend_from_slice(&[table[rgba[i] as usize], table[rgba[i + 1] as usize], table[rgba[i + 2] as usize], rgba[i + 3]]);
        }
    }
    Ok((size, out))
}

fn chosen_file(path: &Path) -> Result<PathBuf, String> {
    if !path.is_absolute() || !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("qoi")) {
        return Err("Choose an absolute local .qoi file.".into());
    }
    let parent = path.parent().ok_or("Choose a folder.")?.canonicalize().map_err(|e| e.to_string())?;
    if !parent.is_dir() {
        return Err("Choose an existing folder.".into());
    }
    let target = parent.join(path.file_name().ok_or("Choose a file name.")?);
    match fs::symlink_metadata(&target) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(target),
        Err(e) => Err(e.to_string()),
        Ok(_) => Err("Choose a new file. The destination already exists.".into()),
    }
}

impl Preview {
    /// Straight sRGB display sample, up to 720 pixels on the long edge.
    pub fn thumbnail(&self) -> ([usize; 2], &[u8]) {
        (self.display.0, &self.display.1)
    }

    pub fn receipt(&self) -> &Receipt {
        &self.receipt
    }
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Call after native confirmation. Publication is the commit point.
    pub fn write(self, mut cancelled: impl FnMut() -> bool) -> Result<Receipt, String> {
        let staged = self.stage(&mut cancelled)?;
        check(&mut cancelled)?;
        staged.publish()
    }

    /// Prepare the file privately. Only the editor with a current grant may publish it.
    pub fn stage(self, mut cancelled: impl FnMut() -> bool) -> Result<Staged, String> {
        check(&mut cancelled)?;
        let target = &self.receipt.destination;
        if chosen_file(target)? != *target {
            return Err("The output folder changed. Preview again.".into());
        }
        let mut stage = Stage::create(target).map_err(|e| e.to_string())?;
        let file = &mut stage.file;
        for chunk in self.bytes.chunks(CHUNK) {
            check(&mut cancelled)?;
            file.write_all(chunk).map_err(|e| e.to_string())?;
        }
        file.sync_all().map_err(|e| e.to_string())?;
        let written = file.metadata().map_err(|e| e.to_string())?;
        if written.len() != self.bytes.len() as u64 {
            return Err(CHANGED.into());
        }
        file.rewind().map_err(|e| e.to_string())?;
        let mut scratch = vec![0; CHUNK];
        for expected in self.bytes.chunks(CHUNK) {
            check(&mut cancelled)?;
            file.read_exact(&mut scratch[..expected.len()]).map_err(|e| e.to_string())?;
            if &scratch[..expected.len()] != expected {
                return Err(CHANGED.into());
            }
        }
        check(&mut cancelled)?;
        Ok(Staged { stage, written, receipt: self.receipt })
    }
}

pub struct Staged {
    stage: Stage,
    written: fs::Metadata,
    receipt: Receipt,
}

impl Staged {
    /// Call while holding the native target stable, after the last live check.
    pub fn publish(self) -> Result<Receipt, String> {
        let target = &self.receipt.destination;
        if chosen_file(target)? != *target {
            return Err("The destination changed. Review the file again.".into());
        }
        let current = self.stage.current().ok_or(CHANGED)?;
        if !unchanged(&self.written, &current) {
            return Err(CHANGED.into());
        }
        fs::hard_link(&self.stage.path, target).map_err(|e| format!("Cannot publish a new picture. {e}"))?;
        Ok(self.receipt)
    }
}

const CHANGED: &str = "The staged picture changed. Preview again.";

struct Stage {
    path: PathBuf,
    file: File,
}

#[cfg(unix)]
fn same_file(a: &fs::Metadata, b: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    (a.dev(), a.ino()) == (b.dev(), b.ino())
}

#[cfg(not(unix))]
fn same_file(a: &fs::Metadata, b: &fs::Metadata) -> bool {
    matches!((a.created(), b.created()), (Ok(x), Ok(y)) if x == y)
}

fn unchanged(a: &fs::Metadata, b: &fs::Metadata) -> bool {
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
            let path = target.with_file_name(format!(".craft-picture-{}-{id}.tmp", std::process::id()));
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

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);
    impl Folder {
        fn new() -> Self {
            static ID: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!("picture-{}-{}", std::process::id(), ID.fetch_add(1, Ordering::Relaxed)));
            fs::create_dir(&path).unwrap();
            Self(path.canonicalize().unwrap())
        }

        fn staged(&self) -> bool {
            self.0.read_dir().unwrap().any(|entry| entry.unwrap().path().extension().is_some_and(|ext| ext == "tmp"))
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn settings() -> Picture {
        serde_json::from_str(include_str!("../../../examples/picture/still.json")).unwrap()
    }

    fn frame(rgba: &[u8]) -> Frame<'_> {
        Frame { width: (rgba.len() / 4) as u32, height: 1, profile: Profile::Srgb, rgba }
    }

    #[test]
    fn sampled_linear_display_preserves_alpha_and_bounds() {
        let (size, pixels) = thumbnail(1, 2048, &[128, 0, 255, 90].repeat(2048), Profile::Linear, &mut || false).unwrap();
        assert_eq!(size, [1, 720]);
        assert_eq!(pixels, [188, 0, 255, 90].repeat(720));
    }

    #[test]
    fn framing_run_boundary_alpha_and_exact_publication() {
        let folder = Folder::new();
        let target = folder.0.join("still.qoi");
        let mut pixels = [0, 0, 0, 255].repeat(63);
        pixels.extend_from_slice(&[9, 8, 7, 255, 9, 8, 7, 0, 9, 8, 7, 0]);
        let preview = settings().preview(Frame { width: 33, height: 2, ..frame(&pixels) }, &target, || false).unwrap();
        // Independent wire vector: opaque black x62 + x1, RGB, RGBA, repeat.
        let expected = b"qoif\x00\x00\x00\x21\x00\x00\x00\x02\x04\x00\xfd\xc0\xfe\x09\x08\x07\xff\x09\x08\x07\x00\xc0\0\0\0\0\0\0\0\x01";
        assert_eq!(preview.bytes(), expected);
        assert!(!target.exists());
        assert_eq!(preview.receipt().destination, target);
        assert_eq!(preview.receipt().size, expected.len());
        assert_eq!(preview.receipt().sha256, crate::package_digest(expected));
        let receipt = preview.write(|| false).unwrap();
        assert_eq!(fs::read(receipt.destination).unwrap(), expected.as_slice());
        assert!(!folder.staged());
    }

    #[test]
    fn settings_cannot_choose_a_path_or_mislabel_a_frame() {
        assert!(serde_json::from_str::<Picture>(r#"{"profile":"linear","max_bytes":100,"path":"out.qoi"}"#).is_err());
        let folder = Folder::new();
        let path = folder.0.join("linear.qoi");
        let mut picture = Picture { profile: Profile::Linear, max_bytes: 23 };
        let pixels = [0, 0, 0, 255];
        assert!(picture.preview(frame(&pixels), &path, || false).is_err());
        let linear = |rgba| Frame { profile: Profile::Linear, ..frame(rgba) };
        assert_eq!(picture.preview(linear(&pixels), &path, || false).unwrap().bytes()[13], 1);
        assert!(picture.preview(linear(&[1, 2, 3, 4]), &path, || false).is_err());
        assert!(picture.preview(linear(&[]), &path, || false).is_err());
        assert!(picture.preview(linear(&[1; 5]), &path, || false).is_err());
        assert!(picture.preview(Frame { width: u32::MAX, height: u32::MAX, ..linear(&pixels) }, &path, || false).is_err());
        assert!(picture.preview(linear(&pixels), Path::new("relative.qoi"), || false).is_err());
        picture.max_bytes = MAX_BYTES + 1;
        assert!(picture.validate().is_err());
    }

    #[test]
    fn changed_stage_cannot_be_published() {
        let folder = Folder::new();
        let path = folder.0.join("review.qoi");
        let stage = settings().preview(frame(&[9, 8, 7, 6]), &path, || false).unwrap().stage(|| false).unwrap();
        fs::write(&stage.stage.path, b"incomplete").unwrap();
        assert!(stage.publish().is_err());
        assert!(!path.exists() && !folder.staged());
    }

    #[cfg(unix)]
    #[test]
    fn a_replacement_at_the_staging_path_is_neither_published_nor_deleted() {
        let folder = Folder::new();
        let path = folder.0.join("review.qoi");
        let stage = settings().preview(frame(&[9, 8, 7, 6]), &path, || false).unwrap().stage(|| false).unwrap();
        let tmp = stage.stage.path.clone();
        fs::rename(&tmp, folder.0.join("moved")).unwrap();
        fs::write(&tmp, b"other").unwrap();
        assert!(stage.publish().is_err());
        assert!(!path.exists());
        assert_eq!(fs::read(&tmp).unwrap(), b"other");
    }

    #[test]
    fn racing_destination_survives_and_stage_is_removed() {
        let folder = Folder::new();
        let path = folder.0.join("shared.qoi");
        let preview = || settings().preview(frame(&[1, 2, 3, 4]), &path, || false);
        let result = preview().unwrap().write(|| {
            if folder.staged() && !path.exists() {
                fs::write(&path, b"other writer").unwrap();
            }
            false
        });
        assert!(result.is_err());
        assert_eq!(fs::read(&path).unwrap(), b"other writer");
        assert!(preview().is_err());
        assert!(!folder.staged());
    }

    #[test]
    fn cancellation_during_encoding_and_staging_leaves_no_file() {
        let folder = Folder::new();
        let path = folder.0.join("cancel.qoi");
        let pixels = [0; 4097 * 4];
        let mut polls = 0;
        assert!(
            settings()
                .preview(frame(&pixels), &path, || {
                    polls += 1;
                    polls == 3
                })
                .is_err()
        );
        let preview = settings().preview(frame(&pixels), &path, || false).unwrap();
        assert!(preview.write(|| folder.staged()).is_err());
        assert_eq!(folder.0.read_dir().unwrap().count(), 0);
    }
}
