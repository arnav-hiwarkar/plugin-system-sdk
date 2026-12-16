mod sequence;

use craft_plugin_review::{PreviewTask, reference::Reference};
use eframe::egui;
use image::{ColorType, DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
use std::{
    io::Cursor,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

pub enum Media {
    Photo(Picture),
    Pair { target: Picture, reference: Picture, second: Option<Picture> },
    Sequence(sequence::Sequence),
    Mics(craft_plugin_lab::dialogue::Tracks),
}

pub struct Picture {
    pub size: [usize; 2],
    pub pixels: Vec<[u8; 4]>,
}

struct Budget {
    bytes: usize,
    pixels: usize,
}

fn decode(path: &Path, stop: &AtomicBool, budget: &mut Budget) -> Result<(DynamicImage, image::metadata::Orientation), String> {
    let check = || if stop.load(Ordering::Relaxed) { Err("Sample cancelled.") } else { Ok(()) };
    check()?;
    let bytes = craft_ext::bounded(path, budget.bytes.min(16 * 1024 * 1024))
        .map_err(|_| "Choose a local image up to 16 MiB within the 96 MiB sequence limit.")?;
    budget.bytes -= bytes.len();
    let Ok(kind @ (ImageFormat::Png | ImageFormat::Jpeg)) = image::guess_format(&bytes) else {
        return Err("Choose a PNG or JPEG sample.".into());
    };
    let mut reader = ImageReader::with_format(Cursor::new(bytes), kind);
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(96 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|e| format!("Cannot open this sample. {e}"))?;
    let (w, h) = decoder.dimensions();
    if w.min(h) == 0 || u64::from(w) * u64::from(h) > 16 * 1024 * 1024 {
        return Err("Choose a sample up to 16 Mi pixels and 8192 pixels per side.".into());
    }
    budget.pixels = budget.pixels.checked_sub(w as usize * h as usize).ok_or("Keep the sequence within 128 Mi pixels in total.")?;
    if !matches!(decoder.color_type(), ColorType::L8 | ColorType::La8 | ColorType::Rgb8 | ColorType::Rgba8) {
        return Err("Choose an 8-bit grayscale or RGB image.".into());
    }
    let orientation = decoder.orientation().map_err(|e| format!("Cannot read sample orientation. {e}"))?;
    check()?;
    let decoded = DynamicImage::from_decoder(decoder).map_err(|e| format!("Cannot decode this sample. {e}"))?;
    check()?;
    Ok((decoded, orientation))
}

fn load(path: &Path, stop: &AtomicBool, reference: bool) -> Result<Picture, String> {
    let mut budget = Budget { bytes: 16 * 1024 * 1024, pixels: 16 * 1024 * 1024 };
    let (decoded, orientation) = decode(path, stop, &mut budget)?;
    picture(decoded, orientation, stop, reference)
}

fn picture(mut decoded: DynamicImage, orientation: image::metadata::Orientation, stop: &AtomicBool, reference: bool) -> Result<Picture, String> {
    let check = || if stop.load(Ordering::Relaxed) { Err("Sample cancelled.") } else { Ok(()) };
    let shrink = decoded.width().max(decoded.height()) > 384;
    let premultiply = shrink && reference && decoded.color().has_alpha();
    if (premultiply || !reference) && decoded.color().has_alpha() {
        let mut rgba = decoded.into_rgba8();
        for row in rgba.rows_mut() {
            check()?;
            for pixel in row {
                let a = u32::from(pixel[3]);
                if a != 255 {
                    for v in &mut pixel.0[..3] {
                        let background = if reference { 0 } else { 128 };
                        *v = ((u32::from(*v) * a + background * (255 - a) + 127) / 255) as u8;
                    }
                    if !reference {
                        pixel[3] = 255;
                    }
                }
            }
        }
        decoded = DynamicImage::ImageRgba8(rgba);
    }
    if shrink {
        // Match the target sampling footprint without letting transparent donor colors bleed in.
        decoded = decoded.thumbnail(384, 384);
        if premultiply {
            let mut rgba = decoded.into_rgba8();
            for row in rgba.rows_mut() {
                check()?;
                for p in row {
                    let a = u32::from(p[3]);
                    if a == 0 {
                        p.0 = [0; 4];
                    } else if a < 255 {
                        for v in &mut p.0[..3] {
                            *v = ((u32::from(*v) * 255 + a / 2) / a).min(255) as u8;
                        }
                    }
                }
            }
            decoded = DynamicImage::ImageRgba8(rgba);
        }
    }
    check()?;
    decoded.apply_orientation(orientation);
    let size = [decoded.width() as usize, decoded.height() as usize];
    if size[0].min(size[1]) < 16 {
        return Err("Use a less extreme aspect ratio and at least 16 pixels on the short side.".into());
    }
    let pixels = decoded.into_rgba8().pixels().map(|p| p.0).collect();
    Ok(Picture { size, pixels })
}

#[derive(Default)]
pub struct SampleMedia {
    pub current: Option<Arc<Media>>,
    pending: Option<PreviewTask<Media>>,
    progress: Option<(Arc<AtomicUsize>, usize)>,
    error: Option<String>,
}

impl SampleMedia {
    pub fn poll(&mut self) -> bool {
        let Some(result) = self.pending.as_ref().and_then(PreviewTask::poll) else { return false };
        self.pending = None;
        self.progress = None;
        match result {
            Ok(media) => {
                self.current = Some(Arc::new(media));
                true
            }
            Err(e) => {
                self.error = Some(e);
                false
            }
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, operation: Reference, pair: bool, triple: bool) -> bool {
        if operation == Reference::Formation {
            ui.weak("Generated sample. No project access.");
            return false;
        }
        let audio = operation == Reference::Dialogue;
        let sequence = operation == Reference::Pulse;
        let label = if triple {
            "Choose target and two references…"
        } else if pair {
            "Choose target and reference…"
        } else if sequence {
            "Choose frame sequence…"
        } else if audio {
            "Choose paired WAV…"
        } else {
            "Choose sample image…"
        };
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            if self.pending.is_some() {
                ui.spinner();
                if let Some((done, count)) = &self.progress {
                    ui.label(format!("Measured {} / {count}", done.load(Ordering::Relaxed)));
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(150));
                }
                if ui.button("Cancel load").clicked() {
                    self.pending = None;
                    self.progress = None;
                }
            } else if ui.button(label).clicked() {
                let picker = rfd::FileDialog::new();
                let picker =
                    if audio { picker.add_filter("Stereo PCM16", &["wav"]) } else { picker.add_filter("PNG or JPEG", &["png", "jpg", "jpeg"]) };
                let wake = ui.ctx().clone();
                let task = if sequence {
                    let Some(mut paths) = picker.pick_files() else { return };
                    if let Err(e) = sequence::prepare(&mut paths) {
                        self.error = Some(e);
                        return;
                    }
                    let done = Arc::new(AtomicUsize::new(0));
                    self.progress = Some((done.clone(), paths.len()));
                    PreviewTask::start_interruptible(
                        move |stop| sequence::load(paths, &stop, &done).map(Media::Sequence),
                        move || wake.request_repaint(),
                    )
                } else if pair {
                    let Some(target) = picker.set_title("Choose target image").pick_file() else { return };
                    let Some(reference) =
                        rfd::FileDialog::new().set_title("Choose read-only reference").add_filter("PNG or JPEG", &["png", "jpg", "jpeg"]).pick_file()
                    else {
                        return;
                    };
                    let second = if triple {
                        let Some(path) = rfd::FileDialog::new()
                            .set_title("Choose second read-only reference")
                            .add_filter("PNG or JPEG", &["png", "jpg", "jpeg"])
                            .pick_file()
                        else {
                            return;
                        };
                        if path == target || path == reference || target == reference {
                            self.error = Some("Choose three distinct images.".into());
                            return;
                        }
                        Some(path)
                    } else {
                        None
                    };
                    PreviewTask::start_interruptible(
                        move |stop| {
                            let target = load(&target, &stop, false)?;
                            let reference = load(&reference, &stop, true)?;
                            let second = second.map(|path| load(&path, &stop, true)).transpose()?;
                            if target.size != reference.size || second.as_ref().is_some_and(|p| p.size != target.size) {
                                return Err("Choose images with matching preview dimensions after orientation.".into());
                            }
                            Ok(Media::Pair { target, reference, second })
                        },
                        move || wake.request_repaint(),
                    )
                } else {
                    let Some(path) = picker.pick_file() else { return };
                    PreviewTask::start_interruptible(
                        move |stop| {
                            if audio { crate::wave::load(&path, &stop).map(Media::Mics) } else { load(&path, &stop, false).map(Media::Photo) }
                        },
                        move || wake.request_repaint(),
                    )
                };
                self.error = None;
                match task {
                    Ok(task) => self.pending = Some(task),
                    Err(e) => {
                        self.error = Some(e);
                        self.progress = None;
                    }
                }
            }
            if self.current.is_some() && ui.button("Use generated sample").clicked() {
                *self = Self::default();
                changed = true;
            }
        });
        if let Some(e) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, e.as_str());
        }
        match self.current.as_deref() {
            Some(Media::Pair { target, second, .. }) => {
                let donors = if second.is_some() { "two read-only references" } else { "one read-only reference" };
                let [w, h] = target.size;
                ui.weak(format!("Target and {donors} · {w} × {h} · target over gray, reference alpha preserved. Excluded from exports."));
            }
            Some(Media::Photo(photo)) => {
                let [w, h] = photo.size;
                ui.weak(format!("Local image · {w} × {h} · alpha over gray · no profile conversion. Excluded from exports."));
            }
            Some(Media::Sequence(frames)) => {
                let [w, h] = frames.size;
                ui.weak(format!(
                    "{} frames · {w} × {h} · filename order · sRGB. Only measurements remain. Excluded from exports.",
                    frames.readings.len()
                ));
            }
            Some(Media::Mics(_)) => {
                ui.weak("Local microphones · left A, right B · complete 100 ms windows. Only levels remain in memory.");
            }
            None if triple => {
                ui.weak("Generated target and two patterned references. Choose three matching images to replace them.");
            }
            None if pair => {
                ui.weak("Generated target and striped reference. Choose two local images of matching dimensions to replace them.");
            }
            None if sequence => {
                ui.weak("Generated shots. Choose 3–360 equal-size PNGs or JPEGs from one folder. Sort by filename with zero-padded numbers. Up to 96 MiB and 128 Mi pixels total.");
            }
            None if audio => {
                ui.weak("Generated microphones. Choose 0.5–60 seconds of stereo PCM16 at 48 kHz. One microphone per channel.");
            }
            None => {
                ui.weak("Generated sample. Local preview images stay out of the plugin.");
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opaque_donor_matches_target_and_transparent_taps_do_not_tint() {
        let stop = AtomicBool::new(false);
        let sample = |transparent, reference| {
            let pixels = image::RgbaImage::from_fn(768, 32, |x, _| {
                if x % 2 == 0 { image::Rgba([255, 0, 0, 255]) } else { image::Rgba([0, 255, 0, if transparent { 0 } else { 255 }]) }
            });
            picture(pixels.into(), image::metadata::Orientation::NoTransforms, &stop, reference).unwrap().pixels
        };
        assert_eq!(sample(false, true), sample(false, false));
        assert!(sample(true, true).iter().all(|p| p[0] >= 253 && p[1] == 0 && (127..=128).contains(&p[3])));
    }
}
