use super::{Budget, decode};
use craft_plugin_lab::pulse::{MAX_FRAMES, Reading};
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};

pub struct Sequence {
    pub readings: Vec<Reading>,
    pub size: [usize; 2],
}

pub fn prepare(paths: &mut [PathBuf]) -> Result<(), String> {
    if !(3..=MAX_FRAMES).contains(&paths.len()) {
        return Err(format!("Choose 3–{MAX_FRAMES} frames in one folder."));
    }
    let folder = paths[0].parent();
    if folder.is_none() || paths.iter().any(|p| p.parent() != folder || p.file_name().is_none()) {
        return Err("Select individual frames from the same folder.".into());
    }
    paths.sort_unstable();
    if paths.windows(2).any(|p| p[0] == p[1]) {
        return Err("Select each frame just once.".into());
    }
    Ok(())
}

pub fn load(paths: Vec<PathBuf>, stop: &AtomicBool, done: &AtomicUsize) -> Result<Sequence, String> {
    let mut budget = Budget { bytes: 96 * 1024 * 1024, pixels: 128 * 1024 * 1024 };
    let mut readings = Vec::with_capacity(paths.len());
    let mut size = None;
    for (i, path) in paths.iter().enumerate() {
        let reading = frame(path, &mut budget, &mut size, stop).map_err(|e| format!("Frame {}. {e}", i + 1))?;
        readings.push(reading);
        done.store(readings.len(), Ordering::Relaxed);
    }
    Ok(Sequence { readings, size: size.ok_or("Choose a sequence.")? })
}

fn frame(path: &Path, budget: &mut Budget, size: &mut Option<[usize; 2]>, stop: &AtomicBool) -> Result<Reading, String> {
    let (mut image, orientation) = decode(path, stop, budget)?;
    image.apply_orientation(orientation);
    let dims = [image.width() as usize, image.height() as usize];
    if *size.get_or_insert(dims) != dims {
        return Err("Use equal dimensions after image rotation.".into());
    }
    Reading::measure_srgb8_until(dims[0], dims[1], image.color().channel_count() as usize, image.as_bytes(), || stop.load(Ordering::Relaxed))
        .map_err(str::to_owned)
}
