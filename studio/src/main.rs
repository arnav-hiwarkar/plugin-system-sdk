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
mod variations;
mod wave;
mod widgets;

fn main() -> eframe::Result {
    if let Some(ok) = craft_ext::bake::worker_entry() {
        std::process::exit(if ok { 0 } else { 1 });
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1100.0, 760.0]).with_min_inner_size([820.0, 550.0]),
        ..Default::default()
    };
    eframe::run_native("Craft Plugin Studio", options, Box::new(|cc| Ok(Box::new(app::Studio::new(cc)?))))
}
