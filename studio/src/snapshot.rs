//! Render one recipe at defaults. No editor, media picker, app profile, or desktop capture.
use crate::{
    document::{self, Artifact},
    preview::Preview,
    sample::View,
};
use craft_plugin_review::Draft;
use eframe::egui;
use std::{
    path::PathBuf,
    sync::mpsc,
    time::{Duration, Instant},
};

pub fn run(options: eframe::NativeOptions) -> Result<(), String> {
    let mut args = std::env::args_os().skip(2).map(PathBuf::from);
    let (Some(source), Some(dest), None) = (args.next(), args.next(), args.next()) else {
        return Err("Use --snapshot recipe.json new-file.png".into());
    };
    if !source.extension().is_some_and(|s| s.eq_ignore_ascii_case("json")) || !dest.extension().is_some_and(|s| s.eq_ignore_ascii_case("png")) {
        return Err("Choose an editable JSON recipe and a new PNG file.".into());
    }
    if dest.try_exists().map_err(|e| e.to_string())? {
        return Err("Choose a new output filename.".into());
    }
    let (draft, _) = document::read(&source)?;
    let artifact = Artifact::prepare(&draft)?;
    let (tx, rx) = mpsc::channel();
    let sheet = Sheet {
        draft,
        artifact,
        preview: Preview::new(),
        view: View::default(),
        dest: Some(dest),
        tx,
        deadline: Instant::now() + Duration::from_secs(30),
    };
    eframe::run_native("Craft panel snapshot", options, Box::new(move |_| Ok(Box::new(sheet)))).map_err(|e| e.to_string())?;
    rx.try_recv().map_err(|_| "Snapshot cancelled.".to_string())?
}

struct Sheet {
    draft: Draft,
    artifact: Artifact,
    preview: Preview,
    view: View,
    dest: Option<PathBuf>,
    tx: mpsc::Sender<Result<(), String>>,
    deadline: Instant,
}

impl eframe::App for Sheet {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.preview.update(&ctx, &self.draft, self.view, None);
        egui::CentralPanel::default().frame(egui::Frame::central_panel(ui.style()).inner_margin(24)).show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(10.0, 9.0);
            ui.horizontal_wrapped(|ui| {
                ui.heading(egui::RichText::new(&self.draft.id).strong());
                ui.label(self.draft.settings.operation().name());
                ui.weak(format!("API {}.{}", self.draft.api[0], self.draft.api[1]));
            });
            ui.separator();
            ui.columns(2, |cols| {
                cols[0].strong("Package controls");
                if self.artifact.controls.is_empty() && self.artifact.colors.is_empty() {
                    cols[0].label("Uses native controls");
                }
                let _ = crate::presentation::defaults(&mut cols[0], &self.draft, &self.artifact.controls);
                for c in &self.artifact.colors {
                    let mut color = c.default;
                    cols[0].horizontal(|ui| {
                        ui.color_edit_button_rgb(&mut color);
                        ui.label(&c.label);
                    });
                }
                let ui = &mut cols[1];
                ui.strong("Generated sample");
                self.preview.show(ui, &mut self.view);
                if let Some(field) = &self.artifact.field {
                    ui.weak(field);
                }
                ui.separator();
                ui.strong("Compatible editors");
                for d in &self.artifact.destinations {
                    if d.compatible.is_ok() {
                        ui.label(format!("{} · {}", d.editor, d.menu.replace(" → ", " / ")));
                    }
                }
                ui.small("Studio preview at package defaults. No editor access granted.");
            });
        });
        if Instant::now() > self.deadline {
            let _ = self.tx.send(Err("Snapshot timed out.".into()));
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        ctx.request_repaint_after(self.deadline.saturating_duration_since(Instant::now()));
        match self.preview.ready() {
            Err(e) => {
                let _ = self.tx.send(Err(e));
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Ok(true) => {
                let Some(dest) = self.dest.take() else { return };
                let tx = self.tx.clone();
                ctx.clone().request_screenshot(move |image| {
                    let _ = tx.send(write(&image, dest));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    ctx.request_repaint();
                });
            }
            _ => {}
        }
    }
}

fn write(image: &egui::ColorImage, dest: PathBuf) -> Result<(), String> {
    use image::ImageEncoder;
    use std::io::Write;
    let [w, h] = image.size;
    if w.saturating_mul(h) > 16 * 1024 * 1024 {
        return Err("Reduce the Studio window size before exporting.".into());
    }
    let bytes: Vec<_> = image.pixels.iter().flat_map(|p| p.to_srgba_unmultiplied()).collect();
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(&bytes, w as u32, h as u32, image::ExtendedColorType::Rgba8)
        .map_err(|e| e.to_string())?;
    std::fs::File::create_new(dest).and_then(|mut f| f.write_all(&png)).map_err(|e| e.to_string())
}
