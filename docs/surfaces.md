# Baking a surface in EffectCraft

[The wave sheet](../examples/surface.json) generates 1,617 vertices and 3,072 triangles. Increase phase by a quarter turn to move the two waves in opposite directions. Increase the layer’s depth to exaggerate the relief without changing topology. For a strip with a half turn, try this recipe instead.

```json
{"kind":"twisted_ribbon","cells":[48,8],"width":0.35,"twist":0.5,"phase":0.0}
```

## Editing the recipe

Both shapes span one local unit along X. UVs run from zero to one, with U increasing along X and V across the surface. Each row starts at U zero. Normals follow the cross product of the U and V tangents.

- `cells` gives columns and rows, each 1–255. For C columns and R rows, allow at most 4,096 vertices from (C + 1)(R + 1) and 8,192 triangles from 2CR. A 63 × 63 grid fills the vertex budget.
- `phase` ranges from −1 to 1 turn. Wrap animated phase in the editor before generating each sample.
- `wave_sheet` adds two sine waves along X and Y, each with half the given `amplitude` (0–0.5). Each integer in `cycles` ranges from zero through one quarter of its axis’s cell count, rounded down.
- `twisted_ribbon` rotates a strip of full `width` (0.01–1) about X. Signed `twist` allows up to eight turns in either direction and needs at least eight columns per turn.

All fields are required. Unknown fields are rejected. Decode into `Surface`, then call `validate()` after edits. Only these fixed formulas run. There is no source language or external resource lookup.

## Native adoption

The SDK exposes the generator under `craft_field::surfaces`. The host can use its existing JSON decoder. The generator uses only the standard library and the crate’s existing serde dependency.

```rust
use craft_field::surfaces::Surface;
use effectcraft_project::{EmbeddedMesh, LayerSource};

fn bake(surface: &Surface, copies: u8, stopped: impl Fn() -> bool)
    -> Result<LayerSource, &'static str>
{
    let count = usize::from(copies);
    if count == 0 {
        return Err("Choose at least one copy.");
    }
    let mesh = surface.mesh(&stopped)?;
    if mesh.vertices.len() * count > 98_304 || mesh.triangles.len() * count > 49_152 {
        return Err("Reduce the grid or the number of copies.");
    }
    let geometry = EmbeddedMesh::new(mesh.vertices, mesh.triangles)?;
    if stopped() {
        return Err("Surface bake cancelled.");
    }
    Ok(LayerSource::Mesh { geometry: geometry.into() })
}
```

For EC-05, preview from the editable recipe and bake one static sample. Generation validates before allocation and polls before allocation, at each row and before return. Discard cancelled or superseded proposals.

For EC-06, reuse the same geometry Arc across Formation layers. Keep Formation’s own count and material checks. Its current `Offer::choose_mesh` reads OBJ bytes. Factor out the post-parse checks in `crates/engine/src/cmd/plugin_review.rs` for generated geometry. The example allows 16 copies under the triangle budget. Recheck totals when the count changes, then check cancellation and the current review target immediately before one undoable apply.

EffectCraft’s `crates/project/src/layer.rs` saves only positions and u16 triangle triples. Advanced 3D scales by width, height and depth, recomputes flat normals and uses a double-sided material in `crates/render/src/three_d/adv/scene.rs`. Smooth normals and UVs remain available to SDK consumers. Reopening the native layer restores the baked shape. Retain the recipe separately for regeneration.
