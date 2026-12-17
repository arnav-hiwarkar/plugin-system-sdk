# Four-point tracking for EffectCraft

Expose `pub mod perspective;` beside `tracking` in craft-field. This CPU helper
produces a reviewed corner pin or stabilization plan. The adapter owns source
access, preview, rendering, persistence and undo.

## Solve one span

Use [regional tracking](tracking.md) crop and luma conventions. Select four
textured features on the same plane in clockwise screen order, starting at
top left. Reserve five pixels of template margin plus travel. Check the grant,
source revision and cancellation before each read. Stream adjacent frames
in a fixed crop, one packed luma plane at a time. Keep a table from zero-based
solve index to source tick. Split at cuts or clock discontinuities.

```rust
use craft_field::{perspective::{Error, Key, Plan, Session}, tracking::Plane};

// Three adjacent 128 × 96 authorized crops. The last frame is reviewed.
fn example(bytes: [&[u8]; 3], mut cancelled: impl FnMut() -> bool) -> Result<Plan, Error> {
    let pins = [[20, 20], [100, 20], [100, 76], [20, 76]];
    let mut s = Session::start(Plane::new(128, 96, bytes[0])?, pins, 6, &mut cancelled)?;
    s = s.push(Some(Plane::new(128, 96, bytes[1])?), None, &mut cancelled)?;
    let reviewed = [[23, 21], [99, 22], [102, 78], [21, 78]];
    s = s.push(Some(Plane::new(128, 96, bytes[2])?), Some(reviewed), &mut cancelled)?;
    s.finish().plan(&[
        Key { frame: 0, corner: 0, offset: [0., 0.] },
        Key { frame: 2, corner: 0, offset: [2., -1.] },
    ], &mut cancelled)
}
```

Each of four independent trackers searches at most 33 × 33 candidate
11 × 11 patches per step. Radius is 1–16. A session holds at most 513
frames including reference, anchors and gaps. Cancellation is cooperative
between searches and during planning. A failed push consumes the session.
No image history survives finish.

Read `Session::loss()` after each push. A weak or ambiguous feature or invalid
measured quad loses the whole frame. While lost, use `push(None, None, ...)`
for each skipped tick. Supply a plane and all four reviewed centers to resume.
Reanchoring preserves the first frame's reference. Never fill gaps with a
previous result. Four correspondences give no redundancy to reject a plausible
wrong match. Inspect evidence and overlays before applying.

## Edit and render

Retain the immutable Solve. Rebuild its Plan after edits without decoding.
Keys must be unique, increasing by (frame, corner), on measured frames,
with corner 0–3. Linear interpolation uses frame index per pin, holding
end values inside each measured span. Missing channels default to zero.
Loss separates spans. In the example, a valid middle frame gets [1, −0.5].
For a drag, map the desired current position through the **uncorrected**
stabilization warp from an empty-key plan and subtract that reference pin.
The solver projects reference plus offset through the raw homography, then
refits from the original quad to those corrected points. A folded correction
invalidates that frame only. Edit the keys to recover it.

`plan.seek(index)` is order independent. None means outside the span.
Show errors as gaps. On success use the frame's corrected corners for native
pin controls. For stabilized output, pull current source pixels with
`frame.transform.placement.map(output_point)`. For a pinned overlay, pull
reference pixels with `frame.transform.stabilization.map(output_point)`.
Convert through crop origin, scale and pixel aspect in both directions.

The f64 fit normalizes each quad independently and verifies both directions
to 0.000001 pixel at the corners. Coordinates and offsets are bounded to
±65536. Call `matrix_for(min, max)` on the actual inclusive output rectangle
before batch sampling. It checks all vertices for denominator safety and
bounded projection. The returned row-major matrix multiplies a column
[x, y, 1] followed by homogeneous division. Keep f64 precision or revalidate
after conversion. Reject unsafe warps. Check the entire filter footprint
against authorized source bounds separately and use transparent borders
outside. The kit does no resampling or automatic cropping.

Keep the source digest, tick table, crop, conversion, reference, anchors,
measurements, evidence, gaps, solver version and keys with the edit.
Recheck revision, write permission and cancellation before applying the
reviewed range in one undoable host command. Discard stale previews.
