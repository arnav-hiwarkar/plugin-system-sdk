use craft_plugin::prelude::*;
#[derive(Inputs)]
struct Glow {
    #[param(default = 1.0, range = 0.0..=1.0)]
    strength: f32,
}
fn glow(source: Image, p: &Glow) -> Result<Image> {
    let bright = source.bright(white(0.8));
    Ok(source.light(bright.blur(Px(24.0)), p.strength, Halo))
}
craft_plugin::plugin! {
    effect "glow" => glow;
}
