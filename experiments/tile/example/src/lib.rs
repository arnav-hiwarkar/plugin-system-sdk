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
craft_tile_author::tile!(window, iris);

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
