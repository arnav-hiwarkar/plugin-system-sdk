# Place native solids on OBJ geometry

Use a local OBJ to lay out editable spheres in an EffectCraft Formation. The package contains a numeric position program, a **Mesh scale** slider and optional sphere physics. Faces guide placement only. This authoring path sends only positions to the editor.

To change the shape of the solids themselves, open a Formation such as
[OrbitPath](../examples/recipes/OrbitPath.craftplugin) in the local EffectCraft build.
Before enabling it, choose **Choose OBJ…** and pick [Lantern](../examples/mesh/lantern.obj).
Review the mesh counts and the selected layer. Preview with the native camera before
applying. EffectCraft embeds a copy of the geometry with editable native transforms.
The original formation bodies still determine collisions. Textures, material libraries,
normals and texture coordinates are unsupported.

## Try two shapes

Run from the kit root with fresh package IDs you own. Each mesh command writes a new editable JSON recipe in the current directory and refuses to overwrite an existing file.

```sh
craft-ext mesh examples/mesh/lantern.obj --id com.example.lantern --edges
craft-ext pack com.example.lantern.json --for effectcraft
craft-ext verify com.example.lantern.json com.example.lantern.craftplugin --for effectcraft

craft-ext mesh examples/mesh/fan.obj --id com.example.fan --surface 28 --drop
craft-ext pack com.example.fan.json --for effectcraft
craft-ext verify com.example.fan.json com.example.fan.craftplugin --for effectcraft
```

In an Advanced 3D composition select a visible unlocked layer. Open **Effect → Plugin Package…**, import the package, review the Formation request and enable it. The [lantern](../examples/mesh/lantern.obj) places 20 spheres at edge midpoints. Orbit the view to see the two diamond rings. Lower **Mesh scale** to 0.5 to halve every offset while keeping sphere sizes fixed. The [fan](../examples/mesh/fan.obj) starts with 28 centers on its pleats. Scrub the motion to see the spheres fall and bounce.

## Choose a layout

```text
craft-ext mesh <geometry.obj> --id <owned-id> [--vertices|--edges|--surface <1..31>] [--drop]
```

- **Vertices** is the default. Each referenced vertex gets one solid in declaration order. Distinct indices at the same position stay separate.
- **Edges** gives one solid per undirected edge, sorted by vertex index pair. Shared edges count once. Quad diagonals are excluded.
- **Surface** divides cumulative triangle area into equal intervals. The midpoint of each interval selects a triangle in file order. A deterministic sequence of barycentric weights places a sample inside it. Quads split across corners one and three. Small faces can receive no samples. Repeated faces count repeatedly.
- **Drop** adds the v1 sphere simulation with gravity, lateral velocity, bounce and a floor over 33 poses. Change the simulation values in the recipe before packing. A nonzero tether connects consecutive centers in placement order. Face connectivity does not create springs or collision surfaces.

The largest dimension of the referenced bounding box spans 72% of the composition’s shorter side at full scale. X and Z retain their directions and OBJ Y points up. All axes share one scale. The box center is the origin. Very close samples can overlap. Change size, color ramp or material in the recipe. Regenerate after changing the count or geometry because the position program selects centers by instance order.

## Export limits

Supply one regular ASCII file up to 256 KiB, with LF or CRLF lines up to 1024 bytes. Use at most 4096 vertices and 4096 faces. Include at least one face.

- Write `v x y z` with finite coordinates within ±1,000,000. Omit colors and weights.
- Write `f a b c` or `f a b c d` in perimeter order. Use one-based indices of earlier vertices or negative relative indices, with −1 denoting the latest vertex. Triangulate concave, warped or larger polygons first. Degenerate faces are rejected.
- Blank lines, `#` comments and `o`, `g`, `s` labels are ignored. All groups share one layout. Remove materials, external references, UVs, normals, slash indices and other directives. No referenced file is opened.
- The editable field supports 31 centers within 128 blocks. Vertex and edge modes reject larger layouts without truncation. Use `--surface 31` for a denser source mesh.

## Rust authoring

Enable the review crate’s `author` feature. The callback can cancel generation and simulation preflight. Pass `None` for a static layout.

```rust
use craft_plugin_review::{Draft, MeshPlacement, ObjMesh, recipe::Simulation};

fn falling_shell(bytes: &[u8], id: &str) -> Result<Draft, String> {
    let mesh = ObjMesh::read(bytes)?;
    let motion = Simulation { bounce: 0.35, ..Simulation::default() };
    mesh.draft(id, MeshPlacement::Surface(24), Some(motion), || true)
}
```

## Attribution

Lantern and Fan version 1 are original geometry authored for this kit from numeric diamond rings and a pleated triangle fan. Both OBJ files and the inline test geometries are available under the kit’s MIT OR Apache-2.0 terms. No third-party assets were used.
