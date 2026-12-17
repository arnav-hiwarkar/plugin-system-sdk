use eframe::egui;

mod app;
mod bake;
mod blocks;
mod brushes;
mod curve;
mod document;
mod gallery;
mod gradient;
mod learning;
mod media;
mod passes;
mod presentation;
mod preview;
mod sample;
mod sampled;
mod snapshot;
mod synthetic;
mod variations;
mod wave;
mod widgets;

fn main() -> eframe::Result {
    if let Some(ok) = craft_ext::bake::worker_entry() {
        std::process::exit(if ok { 0 } else { 1 });
    }
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--sample")) {
        if let Err(error) = synthetic::run() {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return Ok(());
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1100.0, 760.0]).with_min_inner_size([820.0, 550.0]),
        ..Default::default()
    };
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--snapshot")) {
        if let Err(error) = snapshot::run(options) {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return Ok(());
    }
    eframe::run_native("Craft Plugin Studio", options, Box::new(|cc| Ok(Box::new(app::Studio::new(cc)?))))
}
