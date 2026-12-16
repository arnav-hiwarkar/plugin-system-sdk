# Arrange solids on a 3D path

The two [original path examples](../examples/spatial/) use hand-authored points and materials. Run these commands from the kit root with fresh IDs you own. Each spatial command writes an editable recipe in the current directory and refuses to overwrite it.

```sh
craft-ext spatial examples/spatial/folded-loop.json --id com.example.folded
craft-ext pack com.example.folded.json --for effectcraft
craft-ext verify com.example.folded.json com.example.folded.craftplugin --for effectcraft

craft-ext spatial examples/spatial/swing.json --id com.example.swing
craft-ext pack com.example.swing.json --for effectcraft
craft-ext verify com.example.swing.json com.example.swing.craftplugin --for effectcraft
```

In EffectCraft, select a visible unlocked layer in an Advanced 3D composition. Open **Effect → Plugin Package…**, import the package, review its Formation request and enable it to try the controls. The editor receives a regular Formation field and optional v1 simulation. The path file stays with the author. The output uses native solid instances. It contains no mesh, executable code or additional permission.

- [Folded loop](../examples/spatial/folded-loop.json) distributes 40 cubes around six edges. Move **Loop phase** to 0.25 to advance every cube a quarter of the perimeter. The first and last cubes occupy separate slots. For an animated version, run `craft-ext orbit com.example.folded.json --id com.example.turn` and pack the resulting recipe.
- [Swing](../examples/spatial/swing.json) pins the first of 16 spheres and launches the rest under gravity. **Path extent** sets the fraction occupied before simulation. At 1 the chain reaches the last vertex. At 0 all starting centers coincide. Try 0.8 to shorten the initial chain. Edit velocity, tether or floor in the input to change the motion. The solver uses sphere proxies and 33 poses. Springs connect consecutive instances only, even on closed paths.

## Edit the path

Use `craft.spatial.1` JSON up to 8192 bytes. Supply the complete Formation settings, a boolean `closed`, an ordered list of normalized XYZ triples in `points` and optionally `simulation`. Each axis runs from 0 to 1 with 0.5 at the center. Spread scales X and Y, depth scales Z. Both scales use the composition's shorter side.

Open paths take 2–10 vertices and at least two solids. Loops take 3–9 vertices and at least three solids. Omit the repeated closing point. Both allow nine segments, 96 static solids or 48 simulated solids. Each segment must cover at least 1/65536 of the scaled length. A vertical depth-only edge collapses if depth is zero.

Spacing follows distance along the scaled polyline. A sharp bend can bring neighboring solids close together. Rebuild from the path description after changing vertices, spread, depth or count so distances and loop spacing are recalculated. Use a fresh output directory or ID. The generated named blocks remain editable independently.

## Rust authoring

Enable the review crate's `author` feature. Load JSON with `SpatialPath::read(bytes)` or supply points directly. The callback returns false to cancel generation or the simulation preflight.

```rust
use craft_plugin_review::{Draft, SpatialPath, recipe::Formation};

fn bent_row(id: &str, current: impl Fn() -> bool) -> Result<Draft, String> {
    let layout = Formation { count: 9, size: 0.05, ..Formation::default() };
    let vertices = [[0.1, 0.6, 0.2], [0.4, 0.2, 0.8], [0.9, 0.7, 0.5]];
    SpatialPath::new(layout, &vertices, false, None)?.draft(id, current)
}
```
