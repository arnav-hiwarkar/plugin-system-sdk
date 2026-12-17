# Flow host contract

Expose `pub mod flow;` in craft-field. Use `craft_field::flow::{Flow, Pixel}`.
Freeze current and **one** adjacent presentation frame from the same shot, either direction. Resolve timing, pixel aspect, scale and primaries before calling. Never cross a known cut. At a missing handle hold current in the host. Both slices are full, tightly packed, top-left row-major linear premultiplied RGBA32F. RGB may be signed up to magnitude 65504. Alpha is in [0,1] with zero RGB at zero alpha.

All four JSON fields are required. Unknown fields fail. Call `Flow::validate(&self) -> Result<(), &'static str>` after decoding. Radius is 1–8 whole pixels per axis. Time is 0–1 from current to adjacent. Shutter is 0–1 frame intervals of centered spatial blur. Minimum speed is 0–12 pixels per interval and gates blur only. For current-frame blur use time zero. For interpolation alone use shutter zero, which preserves both endpoints exactly.

```rust
use craft_field::flow::{Flow, Pixel};

fn apply(settings: Flow, width: usize, height: usize, current: &[Pixel],
         adjacent: &[Pixel], stop: &dyn Fn() -> bool) -> Result<Vec<Pixel>, &'static str> {
    settings.render(width, height, current, adjacent, stop)
}
```

For preflight or repair, use the same operations separately. All fallible calls use `&'static str` errors.

- `settings.plan(width: usize, height: usize) -> Result<Plan, _>` validates before requesting frames. Each dimension is 1–16384 and area at most 16,777,216. Reserve `plan.scratch_bytes()` for both fields and `plan.output_bytes()` for one rendered frame, excluding borrowed inputs and allocator overhead.
- `plan.estimate(current: &'a [Pixel], adjacent: &'a [Pixel], stop: &dyn Fn() -> bool) -> Result<Pair<'a>, _>` borrows both inputs. Inspect `pair.is_cut()` and `pair.donor(x: usize, y: usize) -> Option<(Motion, Pixel)>` without allocating output. Motion has public `dx: i32`, `dy: i32` from current to adjacent and `confidence: f32` in (0,1]. None means no trusted donor, including out-of-range coordinates. A damaged pixel can itself fail the residual check.
- `pair.render(stop: &dyn Fn() -> bool) -> Result<Vec<Pixel>, _>` returns complete pixels only. Return true to cancel. Repair callers iterating donors must poll cancellation themselves. Recheck the frozen binding and cancellation before publishing.

Each direction searches complete integer translations of 16×16 blocks (8×8 when both axes are at most 128), including smaller edge blocks. Planning caps both searches together at 320 million pixel comparisons on stratified 4×4 grids. Ties favor shortest displacement then scan order. Dense verification counts maximum absolute RGBA errors above 0.12. A strict majority across both directions flags a cut. This heuristic can miss similar edits or reject large moves.

Confidence combines the runner-up margin, dense block fit in both directions and local agreement. Exact inverse motion is required. Rendering pulls bilinear samples from both frames, attenuating uncertain results toward the nearer frame (current at halfway). Cuts and failed matches hold that frame. Blur averages up to nine taps along consistent motion. Textureless areas, thin objects and block boundaries can hold or step.
