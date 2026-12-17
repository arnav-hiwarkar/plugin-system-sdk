# Connected mask reveal

[Editable settings](../examples/reveal.json) start two fronts halfway down the left and right edges. Move both seeds onto the approved shape before applying. EffectCraft can sample the same plan across a shot. PhotoCraft can sample a single progress value into a new mask or selection.

Expose `pub mod reveal;` from craft-field. The host supplies a frozen row-major alpha plane limited to approved pixels, zeroing everything outside the selection before planning. Plan the entire approved rectangle together, since paths may cross tile boundaries. Retain the recipe, progress and mask revision for editing. Rebuild when any input except progress changes.

```rust
use craft_field::reveal::Reveal;

fn sample(settings: &Reveal, size: [u32; 2], alpha: &[f32],
          progress: f32, cancelled: impl FnMut() -> bool)
          -> Result<Vec<f32>, &'static str> {
    settings.coverage(size[0], size[1], alpha, progress, cancelled)
}
```

For playback, reuse `settings.plan(width, height, alpha, &mut cancelled)?` and call `plan.coverage(progress, &mut cancelled)?` in any frame order. The output already includes input alpha. Preserve RGB, profile and all destinations outside the approved region. Discard staged output on error and recheck cancellation and input revision before committing.

## Controls

All settings are required. Deserialize bounded JSON into `Reveal`. Unknown fields, invalid ranges and reversed or empty events fail. Call `validate()` after direct edits. Each number including input alpha and progress must be finite in [0, 1].

- Supply 1–64 seeds as [x, y] pairs. Zero and one refer to the first and last pixel centers on each axis. Nearest pixel wins, with ties going right or down. Duplicate pixels merge. Any blocked seed rejects the plan.
- Positive alpha at or above `threshold` admits travel. Each horizontal or vertical step costs one. Fronts take the shortest route from any seed and never cross diagonally. Holes and unseeded components stay clear. `plan.distance(index)` returns the step count or None for unreachable or out-of-range indices.
- Progress through `start` is clear. From `end` onward every reachable pixel carries its original alpha. The longest shortest path sets the shared travel time across all islands.
- Zero `feather` makes a hard front. Otherwise the smoothstep ramp spans `feather × max(1, longest path)` steps. The front travels the longest path plus the ramp width during the event. An isolated seed fades over the event, or switches on just after start for a hard front. No spatial blur samples neighbors.

## Limits

At most 16,777,216 pixels. Breadth-first planning visits each reachable pixel once in seed order, then up, left, right and down per pixel. Planning reserves two fallible u32 planes, dropping the queue before sampling. Sampling retains one distance plane and reserves one fallible f32 output plane. Peak additional plane storage for one frame is 128 MiB. Each phase checks cancellation before work and at intervals of at most 4,096 pixels, including a final check. No partial plane escapes.
