# Layout guides

Expose `pub mod guides;` in `crates/craft-field/src/lib.rs`. The module uses the existing serde dependency. Import [the recipe](../examples/guides.json) as `craft_field::guides::Guides` with the host's bounded JSON reader. Unknown fields are rejected at every level. Call `validate()` on import and after editing. The host supplies canvas dimensions, selection and existing positions separately at preview time.

```rust
let additions = recipe.plan(width, height, selection, &existing, || cancelled())?;
```

Use native pixels at full resolution, with x increasing right and y increasing down. A vertical guide has an x coordinate. A horizontal guide has a y coordinate. Pass `None` for the whole canvas or `Some(Bounds { left, top, right, bottom })` for a positive rectangle inside it. If the user requests a selection and no valid bounds exist, report that before calling the planner. Selection bounds position the grid. Native guide lines still span the document.

## Editing a recipe

- Choose 0 through 1,000 tracks per axis. Zero disables that axis. Each track contributes both edges. Gutters consume space between equal tracks and require at least two tracks when nonzero.
- Margins inset the grid and baseline region. Any nonzero margin draws all four margin edges. Margins and gutters are finite, nonnegative pixel distances up to 300,000.
- Set `baseline` to null to disable it. Otherwise the first horizontal line starts at the top margin plus a nonnegative offset. Lines repeat through the bottom margin. The smallest step is 0.01 px.
- Each optional safe zone insets each side by the given percentage of the **unmargined** target width or height. Five means the central 90% remains. Use values from zero up to but excluding 50. Title must fit inside action when both are set. These are user choices, with no broadcaster assumptions.

On a blank 1,200 × 800 canvas the example produces verticals at 48, 60, 120, 400, 424, 776, 800, 1080, 1140 and 1152 px. Baselines run from 40 through 760 every 24 px, sharing both horizontal action edges. Repeating the same plan with all additions present returns two empty vectors.

## Native adoption

1. Capture document and target identity, revision, dimensions, selected bounds, existing guides and recipe for review. Check the existing count before copying. The SDK accepts sides of 1 through 300,000 px and at most 16,000 existing positions across both axes. Host limits still apply.
2. In EffectCraft, follow `crates/project/src/comp.rs` and `crates/engine/src/cmd/view.rs`. Respect `project::limits::MAX_SIZE` (30,000 px). Split `comp.guides` by `vertical`, calling `Guide::px(comp.width, comp.height)` for every entry so percentage guides compare at current size. Append only new `Guide { vertical, position, percent: false }` entries in one session edit. Preserve original units and order.
3. In PhotoCraft, copy `doc.guides.vertical` and `horizontal` directly from `crates/doc/src/lib.rs`. Extend those vectors in one session edit, retaining position-keyed colors. The preset ceiling is 300,000 px per side. The 1,000-track limit and strict difference below 0.01 px follow `crates/engine-core/src/guide_layout.rs`. The SDK counts actual candidate edges before deduplication, including baseline lines, up to 16,000. The existing-position ceiling is a separate SDK budget.
4. Preview only the sorted additions. Existing finite positions, including off-canvas lines, win within tolerance on their own axis. Among remaining candidates the first in ascending order wins. Empty additions need no undo entry. Planning checks cancellation during generation, comparison and before returning. A failed plan returns no partial proposal. Surface its error and discard stale previews.
5. On explicit Apply, recheck the captured state and cancellation immediately before the atomic edit. Invalidate on any change, including a resized comp or a changed selection. Verify undo, redo and reopen retain original colors and percentage behavior. Never clear existing guides to install a layout.
