# Choosing what goes in a .craftplugin

If the difference is a setting, ship data. If the editor knows the algorithm,
request that operation. Write a kernel only for arithmetic the host cannot express.

## What works at a9e1287

**Preset.** Copy the [brush pack](../crates/craft-brush-pack/examples/retouch-brushes.json).
For a constant soft brush, keep one entry, set both pressure fields to zero and use
`"requires": ["mask.paint"]`. Format 1 accepts 1–16 brushes in 16 KiB of JSON.
`Pack::load` checks the whole pack against host capabilities. A pressure brush on a
mouse-only host fails instead of changing its feel. A stroke over 256 points or 4096
dabs leaves the mask unchanged. This is an in-memory API outside the package reader.

**Host operation.** The private Glow1 path shows how to ship a recipe. Substitute an
ID you own, then run the remaining commands inside the generated directory.

```text
craft-ext new glow --id studio.example.halo
cd studio.example.halo
craft-ext build
craft-ext test --expect glow-a
craft-ext pack
```

The tool lowers the supported Rust source to data. Pack the tested candidate and
inspect the emitted file with `craft-ext inspect <artifact>`. Rebuild and retest after edits.
[Review::import](../crates/craft-plugin-review/src/lib.rs) replaces the previous session
import even on failure. It checks Glow1 against the pinned SDK. Compare the test line
with `Review::compare`. Even a match leaves the package **Off**.

## Three fixed operations

The example packages select fixed bundled kernel identifiers. Beacon, Dialogue and
Portrait all stay **Off** on review. Their names cannot load author code. At this
revision the [lab](../crates/craft-plugin-lab/src) exposes local Rust functions and the
review reader accepts only Glow1. These calls illustrate what the host would own.

| Example | Author choice | Host work |
| --- | --- | --- |
| Beacon | Set search radius to zero | Apply a flare at the manual anchor |
| Dialogue | Supply two aligned mic tracks and a master | `dialogue::propose` suggests video cuts and preserves master audio |
| Portrait | `retouch.set_gains(0.7, 1.0)?` | Reduce detail while retaining tone under the mask |

## Proposed package and editor contract

1. Keep one review flow for presets, operation requests and a separate executable
   profile. Show publisher, package ID, release version, digest, inputs and intended
   changes. A release number orders updates. It never implies API compatibility.
2. Match the format and operation major exactly. Require the declared minimum minor
   and every required capability. Omit an optional feature only if its absence has
   defined behavior. For an unfamiliar operation, keep the file Off and name the gap.
   “This editor lacks Portrait v2. Update the editor or choose a compatible package.”
3. Before Enable, quote the cost from the selected input and explain the edit.
   “Analyze 60 seconds of two microphones. Preview video cuts. Audio stays unchanged.
   Apply creates one undo step.” Reject over-budget work before fetching data.
4. Bind consent to this digest, editor, operation and scope. Review changed bytes
   again. Preview privately against a frozen selection. On Apply, check the grant
   and revisions atomically with the edit. Cancellation, refusal or stale input
   discards everything. “The selection changed. Preview again. Nothing was applied.”

## Custom compute today is a [local experiment](../experiments/tile/README.md)


```rust
craft_tile_author::tile!(red_shoulder);

fn red_shoulder(tile: &mut [craft_tile_author::Pixel], _width: usize) -> bool {
    for [r, _, _, a] in tile {
        if *a > 0.0 { *r /= 1.0 + *r / *a; }
    }
    true
}
```

Each fresh instance gets at most 64 × 64 premultiplied linear Rec.709 pixels, no
imports, 2 MiB guest memory and 50,000 fuel plus 1,000 per pixel. The module cap is
256 KiB. False, traps, changed alpha or invalid colour discard the tile.

**Before exposing Wasmtime**, demonstrate exact-build authentication and revocation,
isolated compilation and execution with measured peak memory and cancellation time,
and whole-job limits across tiles. Fuel alone gives no deadline. Compare native and
guest output on transparent and edge tiles. Measure cold and warm editor latency
including transfers. In an installed editor, revoke during preview and race Apply
against an edit. Show zero stale output and one reversible edit on success.
