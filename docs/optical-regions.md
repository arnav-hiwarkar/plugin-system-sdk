# Optical input and effect extent

Query the bound stack after field evaluation, animation and preview truncation. Use the full render dimensions and the same positive finite scale as the renderer. Coordinates are already in render pixels.

```rust
use craft_field::optics::{Region, RegionPlan, Stack};

fn plan(stack: &Stack) -> Result<(RegionPlan, RegionPlan), &'static str> {
    let tile = Region::new([48, 32], [16, 16]).ok_or("Invalid tile")?;
    let reads = stack.required_input([1920, 1080], 0.5, tile)?;
    let damage = stack.affected_output([1920, 1080], 0.5, tile)?;
    Ok((reads, damage))
}
```

These are independent questions. The first treats the tile as requested output and visits passes last to first. The second treats it as changed source and visits passes first to last. Each step retains the center for alpha and mixing. A left tap expands reads to the left and affected output to the right. Regions include their minimum and exclude their end. Construction checks endpoint addition. Queries clip partial intersections and reject empty intersections, reversed endpoints, invalid plans and inadmissible frames. The effect extent stays inside the original canvas. It bounds potential influence and says nothing about opaque coverage.

* `bounds` covers geometric support. Grain, Raster, shade-only Lens and zero scaled CRT split preserve the crop. CRT adds only horizontal neighbors, rounded and clamped to 0–32. Kernel uses active taps. Outline and Contour use a one-pixel neighborhood. Clipping includes replicated edge samples.
* Bloom, SoftGlow and Aperture use the renderer's rounded radius clamped to 1–96. The aperture square encloses every chord including rotated polygons. Missing glow taps require no off-canvas source. For a radius-five Bloom, a single emitter can affect a 7 × 7 square at half scale and a 21 × 21 square at double scale.
* Use `with_history` for conservative CPU dependencies and invalidation. Floating-point rolling sums can retain rounding from earlier columns and rows even after a tap expires. Aperture uses horizontal prefix differences. Reads extend to the start of those axes and damage extends to their end. Both rectangles compose through the entire chain.
* `fallback` identifies the first displaced Lens or recursive Diffusion in traversal order by zero-based pass index. Both rectangles then cover the frame. A local footprint that simply fills the canvas needs no fallback. New pass variants require an explicit match arm. Zero Strength yields only original pixel dependencies for the final image.

This is a planning query. Existing renders still read and validate complete frames, including at zero Strength. Keep global coordinates, original edge rules, normalization, phase and canvas dimensions. Passing a smaller image directly to a coordinate-dependent effect changes its geometry. The query grants no access, reserves no resources and makes no GPU execution or bit-equivalence promise.
