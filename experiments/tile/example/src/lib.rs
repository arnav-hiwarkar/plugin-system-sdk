#[cfg(not(feature = "iris"))]
use craft_plugin_lab::grade::{PremultipliedLinearRec709, grade};
use craft_tile_author::Pixel;

#[cfg(not(feature = "iris"))]
craft_tile_author::tile!(warm_print);

#[cfg(not(feature = "iris"))]
fn warm_print(tile: &mut [Pixel], _width: usize) -> bool {
    let warm = [[1.0, 0.1, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 0.8]];
    for rgba in tile {
        let Ok(output) = grade(PremultipliedLinearRec709(*rgba), warm) else { return false };
        *rgba = output.0;
    }
    true
}

#[cfg(feature = "iris")]
craft_tile_author::tile!(window, iris, stencil, relief);

#[cfg(feature = "iris")]
fn iris(tile: &mut [Pixel], window: craft_tile_author::Window) -> bool {
    let [cx, cy, opening, depth] = window.controls;
    let radius = 0.02 + opening * window.phase;
    let aspect = window.frame[0] as f32 / window.frame[1] as f32;
    for (i, pixel) in tile.iter_mut().enumerate() {
        let Some([x, y]) = window.position(i) else { return false };
        let dx = (x - cx) * aspect;
        let dy = y - cy;
        let edge = (((dx * dx + dy * dy).sqrt() - radius) * 12.0).clamp(0.0, 1.0);
        let gain = 1.0 - depth * edge * edge * (3.0 - 2.0 * edge);
        for channel in &mut pixel[..3] {
            *channel *= gain.clamp(0.0, 1.0);
        }
    }
    true
}

#[cfg(feature = "iris")]
fn relief(tile: &mut [Pixel], window: craft_tile_author::Window) -> bool {
    let [w, h] = window.extent.map(|n| n as usize);
    let [turn, contrast, depth, retain] = window.controls;
    let angle = std::f32::consts::TAU * (turn + window.phase);
    let (dy, dx) = angle.sin_cos();
    let mut luma = [0.0; 4096];
    for (&[r, g, b, a], dst) in tile.iter().zip(&mut luma) {
        if a > 0.0 {
            *dst = ((0.2126 * r + 0.7152 * g + 0.0722 * b) / a).clamp(0.0, 1.0);
        }
    }
    for (i, p) in tile.iter_mut().enumerate() {
        let (x, y) = (i % w, i / w);
        let gx = luma[y * w + (x + 1).min(w - 1)] - luma[y * w + x.saturating_sub(1)];
        let gy = luma[(y + 1).min(h - 1) * w + x] - luma[y.saturating_sub(1) * w + x];
        let a = p[3];
        let light = (0.5 + (dx * gx + dy * gy) * (1.0 + contrast * 31.0)).clamp(0.0, 1.0) * a;
        for c in &mut p[..3] {
            let tint = *c - luma[i] * a;
            let shade = (light + retain * tint).clamp(0.0, a);
            *c = (*c + depth * (shade - *c)).clamp(0.0, 16.0 * a);
        }
    }
    true
}
