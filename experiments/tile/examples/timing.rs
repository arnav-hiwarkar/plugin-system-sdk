//! Synthetic 64×64 tile timings. This excludes editor input, conversion, display and compilation.
use craft_plugin_lab::grade::{PremultipliedLinearRec709, grade};
use craft_tile_preview::Kernel;
use std::{hint::black_box, time::Instant};

fn main() -> Result<(), String> {
    let wasm = std::fs::read("target/wasm32-unknown-unknown/release/craft_tile_example.wasm").map_err(|e| format!("Build the example first. {e}"))?;
    let kernel = Kernel::compile(&wasm).map_err(|e| format!("Compile: {e:?}"))?;
    let tile: Vec<_> = (0..4096).map(|i| [i as f32 / 1024., 0.75, 0.25, 1.]).collect();
    let matrix = [[1.0, 0.1, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 0.8]];
    let native = || {
        black_box(&tile)
            .iter()
            .map(|&p| grade(PremultipliedLinearRec709(p), matrix).map(|v| v.0).map_err(|e| format!("{e:?}")))
            .collect::<Result<Vec<_>, _>>()
    };
    let guest = || kernel.preview(64, 64, || true, || black_box(&tile)).map_err(|e| format!("{e:?}"));
    if native()? != guest()? {
        return Err("Mismatch".into());
    }
    let mut samples = [vec![], vec![]];
    for i in 0..220 {
        for j in [i % 2, 1 - i % 2] {
            let start = Instant::now();
            let output = if j == 0 { native()? } else { guest()? };
            black_box(&output);
            let time = start.elapsed().as_nanos();
            if i >= 20 {
                samples[j].push(time);
            }
        }
    }
    for (name, mut series) in ["Native", "Wasm"].into_iter().zip(samples) {
        series.sort_unstable();
        println!("{name} 64x64, 200 samples, median {:.1} µs, p95 {:.1} µs", series[99] as f64 / 1000., series[189] as f64 / 1000.);
    }
    Ok(())
}
