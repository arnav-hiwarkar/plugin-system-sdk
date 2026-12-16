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
craft_tile_author::tile!(window, iris, stencil, relief, separable, rows, columns);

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

#[cfg(feature = "iris")]
fn rows(tile: &mut [Pixel], window: craft_tile_author::Window) -> bool {
    trail(tile, window, 0)
}

#[cfg(feature = "iris")]
fn columns(tile: &mut [Pixel], window: craft_tile_author::Window) -> bool {
    trail(tile, window, 1)
}

#[cfg(feature = "iris")]
fn trail(tile: &mut [Pixel], window: craft_tile_author::Window, axis: usize) -> bool {
    let width = window.extent[0] as usize;
    let length = window.extent[axis] as usize;
    let stride = if axis == 0 { 1 } else { width };
    // One immutable scanline is enough for either separable pass. Initializing a
    // full 64 KiB tile can exhaust the fixed fuel allowance on a 1-pixel edge.
    let mut snapshot = [[0.0; 4]; 64];
    let [horizontal, vertical, split, mix] = window.controls;
    let distance = 1 + (2.0 * [horizontal, vertical][axis]).round() as usize;
    let bias = split * (window.phase - 0.5);
    let weights = [0.5 + bias, 0.5, 0.5 - bias];
    for line in 0..window.extent[1 - axis] as usize {
        let base = if axis == 0 { line * width } else { line };
        for (pos, value) in snapshot[..length].iter_mut().enumerate() {
            *value = tile[base + pos * stride];
        }
        for pos in 0..length {
            let pixel = &mut tile[base + pos * stride];
            let before = snapshot[pos.saturating_sub(distance)];
            let after = snapshot[(pos + distance).min(length - 1)];
            let alpha = pixel[3];
            for (channel, weight) in weights.into_iter().enumerate() {
                let light = before[channel] * weight + after[channel] * (1.0 - weight);
                let center = pixel[channel];
                pixel[channel] = (center + mix * (light - center).max(0.0)).min(16.0 * alpha);
            }
        }
    }
    true
}
