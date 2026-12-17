# Pen strokes

Keep the [style](../crates/craft-brush-pack/examples/stroke-style.json) alongside the brush reference in the author document. Leave the v1 pack and its capability list intact. Bind the pack using actual host capabilities, resolve the brush by name, deserialize the style as `craft_brush_pack::strokes::StrokeStyle` and call `validate()`. Unknown keys fail. Missing settings default to zero and preset spacing. Keep legacy jobs on `Brush::coverage_until` for their original interpolation.

- `pressure_curve` ranges from −1 to 1. Positive values soften light touches. The preset maps the resulting pressure to radius and flow.
- `tilt_offset` moves the stamp along the tilt vector by up to one radius. `tilt_flow` reduces flow by up to 100% at full tilt. Both take 0–1.
- `spacing` accepts 0.05–2 current radii or null to inherit. The minimum step is a quarter pixel. Distance carries across segments.
- `scatter` takes 0–1 radii per axis. Keep the unsigned 32-bit `seed` and ordered strokes together. Scatter advances per dab across the batch, including clipped dabs. Duplicate samples and linearly interpolated midpoints do not advance it.

In PhotoCraft’s portrait job, capture `PenSample` positions in document pixels, pressure in 0–1 and tilt components in −1–1. Use None for unavailable channels. Required channels must be present at every sample. For a mouse, choose a fixed-pressure preset with neutral pressure curve and tilt controls.

Call `style.coverage_until(&brush, w, h, &strokes, origin, cancelled)` with the frozen area origin and existing request cancellation check. Supply 1–64 strokes of 1–256 points each. The existing mask limits, 4096 dabs per stroke and 32 Mi budget for total stamp area apply. Cancellation returns `Refusal::Stroke("cancelled")` and discards private work.

Pass the returned `Mask` through native selection, compositing and undo. Include style, brush, samples and area in preview cache identity. Each `mask.damage_runs()` item gives local row, start column and contiguous nonzero bytes. For replaced previews invalidate old and new runs, expanding for any filter footprint. Check cancellation and document revision again before committing.
