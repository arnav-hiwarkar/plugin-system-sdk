# Linear image filters

Expose the module with `pub mod filters;` in craft-field. Deserialize a size-limited JSON recipe directly into `craft_field::filters::Filter`. Call `validate()` on import and after editing. All fields are required. Unknown fields are rejected.

## Adapter

1. Call `filter.cost(width, height)?` before staging. Reserve a separate destination of `cost.pixels` elements. Frames must have 1 through 8,847,360 pixels. Output takes 16 bytes per pixel. The reported scratch covers fixed work arrays, excluding ordinary call stack and the host's planes.
2. Supply `Input { width, height, source, mask }`. Both planes are dense and row-major. Source and destination use straight linear sRGB `[f32; 4]` with RGB in ±65536 and alpha in [0,1]. Convert premultiplied input before filtering and multiply RGB by the new alpha on return to a premultiplied host.
3. Call `filter.render(input, &mut destination, || token.is_cancelled())?`. Discard staging on any error. Recheck the host grant and revision before committing.

Supply only pixels the host may read. Mask byte 255 permits filtering. All other bytes and zero-alpha pixels pass through unchanged and contribute nothing to neighbors. Use an all-255 mask only for a fully approved frame. Process the complete rectangle since tile boundaries would change edge support and split runs.

## Green screen

[Green screen](../examples/filters/green-screen.json) removes a green backing. Sample the screen in linear [0,1] RGB with at least 0.05 between the highest and lowest channels. Each color is divided by its peak positive channel with a 0.0001 floor, ignoring negative components for matching. The largest channel difference determines the matte. Within tolerance the matte is zero. A smooth ramp reaches one over softness (at least 0.001). Their sum cannot exceed one.

Refine blends fractional mattes toward a local average with four alpha-weighted neighbors. Output alpha equals source alpha times the refined matte. Despill reduces the positive component along the screen's color axis in proportion to rejected coverage. Both strengths range from zero to one. Work is linear with at most five matte evaluations per pixel and no scratch array.

## Vertical streaks

[Vertical streaks](../examples/filters/vertical-streaks.json) moves brighter pixels down within midtones. Luminance uses linear Rec. 709 weights and an inclusive interval. A mask gap, zero alpha, or out-of-range sample ends a run. Runs start at the top or left and split every 2–1024 pixels according to max_run. Brightness increases toward right, left, down or up. Equal values retain scan order. Each RGBA tuple moves intact.

Sorting takes O(pixels × log(max_run)) time and a fixed array of 1024 indices. Both filters poll cancellation at most 256 scan positions apart and before success. An individual run sort completes before polling again.

Both recipes and all synthetic test pixels were authored for this module.
