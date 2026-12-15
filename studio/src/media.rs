use craft_plugin_review::{PreviewTask, reference::Reference};
use eframe::egui;
use image::{ColorType, DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
use std::{
    io::Cursor,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

pub enum Media {
    Photo(Picture),
    Mics(craft_plugin_lab::dialogue::Tracks),
}

pub struct Picture {
    pub size: [usize; 2],
    pub pixels: Vec<[u8; 4]>,
}

fn load(path: &Path, stop: &AtomicBool) -> Result<Picture, String> {
    let check = || if stop.load(Ordering::Relaxed) { Err("Sample cancelled.") } else { Ok(()) };
    check()?;
    let bytes = craft_ext::bounded(path, 16 * 1024 * 1024).map_err(|_| "Choose a local PNG or JPEG up to 16 MiB.")?;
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
    if !matches!(decoder.color_type(), ColorType::L8 | ColorType::La8 | ColorType::Rgb8 | ColorType::Rgba8) {
        return Err("Choose an 8-bit grayscale or RGB image.".into());
    }
    let orientation = decoder.orientation().map_err(|e| format!("Cannot read sample orientation. {e}"))?;
    check()?;
    let mut decoded = DynamicImage::from_decoder(decoder).map_err(|e| format!("Cannot decode this sample. {e}"))?;
    check()?;
    if decoded.color().has_alpha() {
        let mut rgba = decoded.into_rgba8();
        for row in rgba.rows_mut() {
            check()?;
            for pixel in row {
                let a = u32::from(pixel[3]);
                if a != 255 {
                    for v in &mut pixel.0[..3] {
                        *v = ((u32::from(*v) * a + 128 * (255 - a) + 127) / 255) as u8;
                    }
                    pixel[3] = 255;
                }
            }
        }
        decoded = DynamicImage::ImageRgba8(rgba);
    }
    if w.max(h) > 384 {
        decoded = decoded.thumbnail(384, 384);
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
    error: Option<String>,
}

impl SampleMedia {
    pub fn poll(&mut self) -> bool {
        let Some(result) = self.pending.as_ref().and_then(PreviewTask::poll) else { return false };
        self.pending = None;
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

    pub fn show(&mut self, ui: &mut egui::Ui, operation: Reference) -> bool {
        if matches!(operation, Reference::Formation | Reference::Pulse) {
            ui.weak("Generated sample. No project access.");
            return false;
        }
        let audio = operation == Reference::Dialogue;
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            if self.pending.is_some() {
                ui.spinner();
                if ui.button("Cancel load").clicked() {
                    self.pending = None;
                }
            } else if ui.button(if audio { "Choose paired WAV…" } else { "Choose sample image…" }).clicked() {
                let picker = rfd::FileDialog::new();
                let picker =
                    if audio { picker.add_filter("Stereo PCM16", &["wav"]) } else { picker.add_filter("PNG or JPEG", &["png", "jpg", "jpeg"]) };
                let Some(path) = picker.pick_file() else { return };
                self.error = None;
                let wake = ui.ctx().clone();
                match PreviewTask::start_interruptible(
                    move |stop| {
                        if audio { crate::wave::load(&path, &stop).map(Media::Mics) } else { load(&path, &stop).map(Media::Photo) }
                    },
                    move || wake.request_repaint(),
                ) {
                    Ok(task) => self.pending = Some(task),
                    Err(e) => self.error = Some(e),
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
            Some(Media::Photo(photo)) => {
                let [w, h] = photo.size;
                ui.weak(format!("Local image · {w} × {h} · alpha over gray · no profile conversion. Excluded from exports."));
            }
            Some(Media::Mics(_)) => {
                ui.weak("Local microphones · left A, right B · complete 100 ms windows. Only levels remain in memory.");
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
