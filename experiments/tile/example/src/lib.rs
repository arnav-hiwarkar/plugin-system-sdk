use craft_plugin_lab::grade::{PremultipliedLinearRec709, grade};
use craft_tile_author::Pixel;

craft_tile_author::tile!(warm_print);

fn warm_print(tile: &mut [Pixel], _width: usize) -> bool {
    let warm = [[1.0, 0.1, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 0.8]];
    for rgba in tile {
        let Ok(output) = grade(PremultipliedLinearRec709(*rgba), warm) else { return false };
        *rgba = output.0;
    }
    true
}
