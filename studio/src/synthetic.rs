//! Headless samples for sharing an editable recipe. Only Studio-generated inputs are read.
use crate::{
    document::Artifact,
    sample::{self, Output, View},
};
use craft_plugin_review::{Draft, glow::MAX_PACKAGE_BYTES};
use image::{ExtendedColorType, ImageEncoder};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

pub fn run() -> Result<(), String> {
    let mut args = std::env::args_os().skip(2).map(PathBuf::from);
    let (Some(source), Some(folder), None) = (args.next(), args.next(), args.next()) else {
        return Err("Use --sample recipe.json new-folder".into());
    };
    let bytes = craft_ext::bounded(&source, MAX_PACKAGE_BYTES).map_err(|e| e.to_string())?;
    let draft = Draft::read(&bytes)?;
    let artifact = Artifact::prepare(&draft)?;
    let view = View::default();
    let output = sample::render(draft.recipe()?, view, None, &AtomicBool::new(false))?;
    std::fs::create_dir(&folder).map_err(|e| format!("Choose a new sample folder. {e}"))?;
    let result = save(&folder, output)?;
    let report = json!({
        "schema":"craft.sample.1", "input":"Studio generated sample", "id":artifact.status.id,
        "package_sha256":artifact.status.digest, "operation":draft.settings.operation().name(),
        "controls":artifact.controls.iter().map(|c| &c.label).collect::<Vec<_>>(),
        "result":result,
    });
    let json = serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?;
    craft_ext::publish(&folder.join("sample.json"), &json, false).map_err(|e| e.to_string())
}

fn save(folder: &Path, output: Output) -> Result<Value, String> {
    let png = |file: &str, [w, h]: [usize; 2], pixels: &[u8], color: ExtendedColorType| {
        let mut bytes = Vec::new();
        image::codecs::png::PngEncoder::new(&mut bytes).write_image(pixels, w as u32, h as u32, color).map_err(|e| e.to_string())?;
        craft_ext::publish(&folder.join(file), &bytes, false).map_err(|e| e.to_string())
    };
    Ok(match output {
        Output::Picture { size, before, after, caption } => {
            png("before.png", size, &before, ExtendedColorType::Rgba8)?;
            png("after.png", size, &after, ExtendedColorType::Rgba8)?;
            let changed = before.chunks_exact(4).zip(after.chunks_exact(4)).filter(|(a, b)| a != b).count();
            json!({"kind":"picture","size":size,"before":"before.png","after":"after.png","caption":caption,"changed_pixels":changed})
        }
        Output::Scene(rgb) => {
            png("scene.png", [256, 256], &rgb, ExtendedColorType::Rgb8)?;
            json!({"kind":"scene","image":"scene.png"})
        }
        Output::Exposure { values, curve, .. } => {
            let tracks = curve.tracks().map(|(ch, v)| json!({"name":ch.label(),"neutral":ch.neutral(),"samples":v})).collect::<Vec<_>>();
            json!({"kind":"exposure","measured_stops":values,"shot_boundaries":curve.boundaries,"tracks":tracks})
        }
        Output::Shots { levels, cuts, regions, volume } => {
            let cuts = cuts.iter().map(|c| json!({"sample":c.sample,"camera":format!("{:?}",c.angle)})).collect::<Vec<_>>();
            let keys = volume.map(|v| v.iter().map(|k| json!({"sample":k.sample,"reduction_db":k.reduction_db})).collect::<Vec<_>>());
            let regions = regions.map(|v| {
                v.iter().map(|r| json!({"start":r.start,"end":r.end,"kind":format!("{:?}",r.kind),"peak_db":r.peak_db})).collect::<Vec<_>>()
            });
            json!({"kind":"dialogue","sample_rate":48000,"window":craft_plugin_lab::dialogue::WINDOW,"levels":levels,"cuts":cuts,"volume":keys,"regions":regions})
        }
    })
}
