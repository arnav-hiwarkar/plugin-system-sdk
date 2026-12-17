# Editing temporal easing

The panel edits a normalized segment with fixed endpoints (0, 0) and (1, 1). Time runs right and progress runs up. Drag the start or end handle, or focus the plot and press Space to switch. Arrows move by 0.01. Snap rounds both coordinates to a 5% grid with a small inset at the ends of the time axis. Shift + arrow moves by 0.001 even with snapping enabled. Enter exact fractions in Time and Progress, or set Influence and Velocity ×. Numeric edits bypass snapping. Reset restores zero velocity and one-third influence at both ends.

Velocity × is a multiple of the segment's mean velocity. A value of 1 follows the mean, 0 rests and a negative number reverses direction. Changing influence in velocity mode preserves the slope. Changing time directly preserves the handle height. The incoming handle measures influence and rise back from (1, 1). The preview solves the cubic for elapsed time before evaluating progress.

Time handles must be ordered and within 0.001–0.999. This conservative editor excludes some crossed handles that native playback accepts. Keep existing native data untouched when it cannot be represented. Progress handles can reach −0.5 to 1.5. For spatial segments keep both ordered within 0–1 so motion along the path never reverses. Invalid edits retain the last valid curve.

## Host integration

The macro uses the caller's egui. Keep a `craft_plugin_review::easing::Curve` in local draft state and pass a unique stable ID scoped to the selection.

```rust
let changed = craft_plugin_review::easing_panel!(ui, ("ease", selection_generation), &mut draft);
```

Only a change to the curve returns true. Selection, focus and snapping preferences stay in egui. A draft change should invalidate the previous preview. The normalized plot shows the complete proposed shape when both adjacent keys are selected. An unselected neighbour keeps its own handle and can change the resulting segment. Show native playback for the actual result.

1. Resolve 1–128 distinct selected keys from an approved snapshot. Use a stable identity such as layer, property and local tick together. Reject missing, muted, locked, expression-driven, roving or unsupported targets. Follow the existing host track limits. A missing key is an error. Use an absent side only at a true track boundary.
2. Build a `SelectedKey` for each target. For each side take the adjacent active segment in forward order using native layer seconds. Supply signed end minus start for a scalar or three separate component deltas for Scale. For Position supply the native spatial segment length including tangents, using the same active keys as playback. An isolated key or a path of length at most 1e-12 cannot express a useful edit.
3. Call `draft.propose(&selected)`. Each result has the same identity and order. Speed equals signed change divided by seconds times the normalized slope. A flat component stays flat. Position gets one speed along the path. Influence is a fraction. Nonfinite results or speeds above one billion units per second in magnitude reject the batch. Increase key spacing or reduce velocity. Split mixed selections if motion paths prevent overshoot.
4. Before applying, recheck the source revision, selection, neighbours and locks. Discard stale proposals and request a fresh preview. Apply returned sides as explicit temporal Bézier eases, clear temporal automatic and continuous flags and preserve absent sides, key times, values, spatial tangents and unrelated metadata. Use a single native undo transaction and skip no-op writes.

The primitive never opens a document or commits edits. Host verification still needs a mixed selection with one unselected neighbour, lock and stale rejection with no writes, preview versus playback, cancel, one-step undo and reopen. Check keyboard focus and screen reader feedback in the host panel.
