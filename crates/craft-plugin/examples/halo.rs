use craft_plugin::author::{ControlStyle, ControlView, Draft, Op, Program, Settings, Wire};
use std::io::{self, Write};

fn ring<'id>(p: &mut Program<'id>, center: Wire<'id>) -> Result<Wire<'id>, String> {
    let uv = p.apply(Op::Uv, [])?;
    let distance = p.apply(Op::Distance, [uv, center])?;
    let radius = p.slider("Radius", 0.28, 0.0..=1.0)?;
    let delta = p.apply(Op::Sub, [distance, radius])?;
    let span = p.apply(Op::Abs, [delta])?;
    let inner = p.scalar(0.0)?;
    let outer = p.slider("Soft width", 0.035, 0.001..=0.25)?;
    p.apply(Op::Smooth, [inner, outer, span])
}

fn main() -> Result<(), String> {
    let settings = Settings::Portrait { radius: 3, detail_gain: 1.0, tone_gain: 1.0 };
    let draft = Draft::build_program("studio.example.halo", [1, 0, 0], settings, |p| {
        let center = p.point("Center", [0.5, 0.5])?;
        let outside = ring(p, center)?;
        let ink = p.color("Light", [1.0, 0.74, 0.18])?;
        let pixel = p.apply(Op::Original, [])?;
        p.apply(Op::Mix, [ink, pixel, outside])
    })?;
    let draft = draft
        .with_style(
            "Center X",
            ControlStyle {
                view: ControlView::Pad,
                tab: "Position".into(),
                hint: "Drag the center point on the preview.".into(),
                ..Default::default()
            },
        )?
        .with_style("Center Y", ControlStyle { tab: "Position".into(), ..Default::default() })?
        .with_style("Radius", ControlStyle { tab: "Ring".into(), view: ControlView::Dial, ..Default::default() })?
        .with_style("Soft width", ControlStyle { tab: "Ring".into(), section: "Edge falloff".into(), logarithmic: true, ..Default::default() })?;
    let (source, recipe) = draft.prepare()?;
    let data = match std::env::args().nth(1).as_deref() {
        None | Some("--source") => source,
        Some("--package") => recipe.pack()?,
        _ => return Err("Use --source or --package.".into()),
    };
    io::stdout().lock().write_all(&data).map_err(|e| e.to_string())
}
