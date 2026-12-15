# Share a brush preset

Copy [the example pack](examples/retouch-brushes.json), change the name and edit a preset.
Version 1 describes round stamps with a radial falloff. Use one to sixteen presets and keep the
whole UTF-8 JSON file within 16 KiB. The parser accepts no external paths, images, scripts or modules.

- `radius` is 0.5–64 mask pixels at full pressure. `spacing` is 0.05–2 times the current radius.
- `hardness` is the solid fraction of the radius. `flow` is the fraction of remaining coverage
  added per dab. Both range from 0 to 1.
- `pressure_size` and `pressure_flow` control how much to reduce size and flow when pressure falls.
  Use 0 for both and remove `input.pressure` from `requires` for a constant brush. The whole pack
  must be compatible. A host never invents pressure for a preset requiring it.

## Host use

```rust
use craft_brush_pack::{EXAMPLE_PACK, Mask, Pack, Refusal, StrokePoint};

fn preview() -> Result<Mask, Refusal> {
    let pack = Pack::load(EXAMPLE_PACK, &["mask.paint", "input.pressure"])?;
    let brush = pack.brush("soft-airbrush")?;
    let mut mask = Mask::new(64, 64)?;
    brush.paint(&mut mask, &[
        StrokePoint { x: 10., y: 16., pressure: 0.2 },
        StrokePoint { x: 52., y: 40., pressure: 1.0 },
    ])?;
    Ok(mask)
}
```

The adapter supplies one complete stroke in mask coordinates and owns preview, cancellation,
selection clipping and undo. Masks allow up to 8192 pixels per side and 24 MiB total. Strokes allow 256 points
and 4096 dabs. A refusal leaves the mask unchanged. The reference lab feeds the same coverage
to portrait retouch and a tracked light. This does not install brushes in any editor.
