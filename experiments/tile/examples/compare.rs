use craft_plugin_lab::grade::{PremultipliedLinearRec709, grade};
use craft_tile_preview::Kernel;

fn main() -> Result<(), String> {
    let wasm = std::fs::read("target/wasm32-unknown-unknown/release/craft_tile_example.wasm")
        .map_err(|e| format!("Build the example for wasm32-unknown-unknown in release mode first. {e}"))?;
    let kernel = Kernel::compile(&wasm).map_err(|e| format!("Module: {e:?}"))?;
    let warm = [[1.0, 0.1, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 0.8]];
    let mut checked = 0;
    let mut changed = 0;
    for (width, height) in [(1, 1), (37, 13), (64, 64)] {
        let input: Vec<_> = (0..width * height)
            .map(|i| {
                let a = (i % 5) as f32 / 4.0;
                [a * (i % 17) as f32, a * 0.5, a * (i % 21) as f32 / 20.0, a]
            })
            .collect();
        let output = kernel.preview(width, height, || true, || &input).map_err(|e| format!("Preview: {e:?}"))?;
        for (&source, pixel) in input.iter().zip(output) {
            let native = grade(PremultipliedLinearRec709(source), warm).map_err(|e| format!("Native: {e:?}"))?;
            if native.0.map(f32::to_bits) != pixel.map(f32::to_bits) {
                return Err(format!("Pixel {checked} differs: {native:?} versus {pixel:?}"));
            }
            checked += 1;
            changed += usize::from(pixel != source);
        }
    }
    if changed == 0 {
        return Err("The example left every pixel unchanged.".into());
    }
    println!("{} byte Wasm guest. {checked} RGBA pixels agree bit-for-bit with native on this build, {changed} changed.", wasm.len());
    Ok(())
}
