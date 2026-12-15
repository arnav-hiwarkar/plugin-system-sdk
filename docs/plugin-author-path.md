# Make a Craft plugin

Use the kit and editors from the same local handoff. These are development interfaces.
The source and package pairs in [examples/recipes](../examples/recipes/) are ready for the
first editor walk. This pass has no editor or runtime qualification.

## Start with one source file

After building the CLI in the verification phase, choose `beacon`, `dialogue` or `portrait`.
Use a dotted ID you own. This example starts in an empty directory.

```text
craft-ext new portrait --id studio.example.cool
```

Edit `studio.example.cool.json`. This version reduces red and green inside a mask.

```json
{
  "schema": "craft.recipe.1",
  "id": "studio.example.cool",
  "version": [1, 0, 0],
  "api": [1, 2],
  "settings": {
    "Portrait": { "radius": 3, "detail_gain": 1.0, "tone_gain": 1.0 }
  },
  "field": {
    "version": 1,
    "nodes": ["Source", {"Constant": [0.9, 0.95, 1.0]}, {"Mul": [0, 1]}]
  }
}
```

```text
craft-ext pack studio.example.cool.json
craft-ext inspect studio.example.cool.craftplugin
```

Pack validates the declaration, encodes one stored `craft.v1` member and reads it back.
It writes beside the source. Choose a new source filename when a different output already
exists. Inspect prints the ID, version, SHA-256 digest, controls and requested capabilities.
The digest identifies bytes. It makes no claim about the creator.

For typed Rust authoring, depend on the kit's `craft-plugin` crate with feature `recipes`.
The [author module](../crates/craft-plugin/src/lib.rs) exports `Recipe`, `Settings`,
`Field`, `Node` and `PackFile`. Build the same declaration with `Recipe::new`, assign
optional resources, and use `pack()?` to get the file bytes. Only data travels into the editor.
No author-supplied Rust, library, Wasm, file path or network request is accepted in this format.

## Open the result

Choose your file in the appropriate dialog. The package starts Off. Check the ID,
version, digest, permission and selected target. Enable explicitly, preview, then cancel
unchanged or apply once. A changed file needs a new import. An edit or target change
requires a fresh review. An imported file is never consulted again during that grant.

| Editor and native target | Menu | Simple example | Custom computation |
|---|---|---|---|
| EffectCraft, one unlocked visible layer at the current frame | Effect → Plugin Package… | [Arctic](../examples/recipes/Arctic.json) follows cool highlights | [Orbit](../examples/recipes/Orbit.json) projects a tilted orbit and bakes native position and brightness keys |
| FilmCraft, one normal-speed multicam clip, two shown cameras with synchronized embedded microphones, 48 kHz sequence | Clip → Multi-Camera → Dialogue… | [Roundtable](../examples/recipes/Roundtable.json) holds longer shots | [Interview](../examples/recipes/Interview.json) favors the starting camera and blocks switches during the first 8% and last 5% |
| PhotoCraft, selection on an unlocked RGB8 pixel layer | Filter → Plugins → Portrait Retouch… | [Texture](../examples/recipes/Texture.json) lifts detail | [Moon](../examples/recipes/Moon.json) reconstructs depth from a disk, normalizes its surface and shades it with a directional light |

The editor owns preview, adoption, undo and save. EffectCraft stores ordinary effect
properties. FilmCraft proposes only picture edits and keeps master audio. PhotoCraft
applies the reviewed full-resolution RGB result and retains native opacity. Reopening
a saved edit needs no grant. A new invocation always does.

Each editor enables just its own `craft-plugin-lab` feature (`beacon`, `dialogue` or
`portrait`) with default features disabled. The full lab and demos stay available
to developers. The kit admits up to two active preview workers per process so
closing and reopening a dialog cannot leave an unlimited number of jobs running.
Cancel drops the right to apply immediately. A native decoder may take longer to stop.

## API 1.2

The schema defines the carrier member. `version` is the author's release triple.
`api` is the required [major, minor] of the kit. The major must match and the requested
minor must be supported. API 1.0 supports settings. 1.1 adds Portrait fields and brush
packs. 1.2 adds motion and audio fields plus Sin and Div. A host must offer every used
capability. Unknown fields, forward references, wrong adapters and unsupported versions
are refused. No silent fallback. The source is limited to 64 KiB and IDs to 64 ASCII
characters outside the kit's reserved namespaces.

| Settings variant | Required controls and units |
|---|---|
| Beacon | `search` 0–512 px (0 is manual), `threshold` and `intensity` 0–16, `radius` 0.5–512 px, `color` three unit channels, `streak` and `ring` 0–1, `angle_degrees` −360 to 360 |
| Dialogue | `hold_windows` 5–100, `confirm_windows` 1 up to hold, `margin_db` 0–24. One window is 100 ms. Overlap must fit at least one hold and at most 600 seconds |
| Portrait | `radius` 1–8 px, `detail_gain` and `tone_gain` 0–2, neutral 1. The selection bounds must be 2–8192 pixels per side, at most 24 × 1024² pixels |

### Vector fields

Every node writes a three-component register. References are zero-based numbers of
earlier nodes. The last register supplies the result. Intermediate components clamp to
±65536, output to [0, 1]. Only finite constants within those bounds are accepted.

- `Source` supplies the input below. `Position` is available only to Portrait. It gives
  pixel-center [x, y, 0] in the selection bounds, centered with y up and two units
  along the shorter side.
- `Constant` takes three values. `Add`, `Sub`, `Mul`, `Div`, `Min`, `Max` and `Step`
  take two register numbers and operate component by component. Div returns zero for a
  denominator smaller than 1e−8 in magnitude. Step returns one where the second value
  meets or exceeds the first.
- `Dot` broadcasts its scalar result. `Cross` returns a vector. `Normalize` returns
  zero for lengths at or below 1e−8. `Abs`, `Sin` (radians) and `Sqrt` (negative
  input becomes zero) are unary. `Mix` interpolates two registers by a third clamped
  to [0, 1].

| Adapter | Source | Result |
|---|---|---|
| Beacon | [t, t, t] for 65 samples across the layer, t from 0 to 1 | [x, y, intensity multiplier]. Light Position offsets the normalized path. At least two frames are needed |
| Dialogue | RMS of starting and alternate microphones, then elapsed fraction | Two energy multipliers and a gate. Gate below 0.5 resets confirmation. Hold, silence floor and margin remain in force |
| Portrait | Normalized straight RGB8 in document encoding after tone and detail adjustment | Straight RGB, blended once under selection and brush coverage. Transparent pixels retain their RGB |

The [field evaluator](../crates/craft-field/src/lib.rs) accepts 1–32 nodes, with at
most 128 × 1024² pixel-node evaluations per picture. It reuses up to 24 KiB of register
storage. It has no loops in the author language, imports, neighboring reads or mutable
state. Optimizations and latency still need measurement.

### Reuse brushes

Embed the object in [retouch-brushes.json](../crates/craft-brush-pack/examples/retouch-brushes.json)
as `brushes` alongside Portrait settings. Other hosts can call `craft_brush_pack::Pack::load`
on the same standalone file. Declare `mask.paint` and, if used, `input.pressure`. A mouse-only
host can require a separate preset with both pressure coefficients zero. Format 1 allows
1–16 brushes in 16 KiB. One mask job allows 64 strokes of up to 256 points each, at most
4096 dabs per stroke and 32 × 1024² bounding-square samples in total.

## Other profiles and limits

The [bundled files](../examples/reference/) keep their canonical fixed identities.
`craft-ext reference beacon` exports one. These imports follow the same consent path.
The older fixed Glow author walk (`new glow`, `build`, `test --expect glow-a`, `pack`)
is separate. Even a matching Glow receipt stays Off and cannot start these adapters.

The [import-free Wasmtime tile experiment](../experiments/tile/README.md) stays outside
editors. Its per-tile fuel and memory limits do not settle process isolation, whole-job
limits, cancellation latency or revocation. Those are prerequisites for any executable
profile. These packages provide bounded vector math only.
