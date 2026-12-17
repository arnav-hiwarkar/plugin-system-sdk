# Portable perspective tracks

[Sign example](../examples/track-data/sign.json) is a hand-authored synthetic track. A sign moves two pixels right per frame. An additional two-pixel correction on the upper-left corner ramps in over the three frames. On the middle frame the resulting source point is (115.5, 62.5).

Use `craft_plugin_review::track_data`. Capture the original `perspective::Solve` and sorted `perspective::Key` slice with `Track::capture(source, &solve, &keys)`. The file contains measurements and edits. Each reader derives corrected points, losses and transforms. There is no footage, file location, project identity, package, permission or executable payload.

## Version 1

UTF-8 JSON, at most 256 KiB. The root and source are named objects with required fields. Unknown and duplicate fields fail. See the example for the array shapes.

- `schema` is `craft.track.1`.
- `source.size` is square-pixel footage width and height, each 32–16384 and at most 33,554,432 pixels together. Integer `origin` places the upper-left crop pixel in that image. Integer `crop` gives width and height, each 32–1024. The whole crop must fit. Crop area times frame count cannot exceed 33,554,432.
- `source.rate` gives frames per second as [numerator, denominator], each 1–1,000,000. `first` is a nonnegative zero-based footage frame. Frame i corresponds to first + i, within signed 64-bit range. There are 2–120 consecutive slots including losses.
- `frames` starts with a `manual` quad of integer centers. A quad has four [x,y] points in clockwise screen order, starting at the upper left and preserving correspondence. Crop-local (0,0) is the first pixel center. Positive x goes right and positive y goes down. All measurements fit the crop and must pass the kit perspective fit. A `matched` entry pairs a quad and four confidence values from 0.75 through 1. Measurements and confidence use binary32 precision.
- A `feature` loss carries [corner, confidence] with confidence in [0,0.75). The string `"geometry"` records a failed fit. Only `"needs_anchor"` gaps or a fresh manual quad may follow a loss. A track may end lost.
- `keys` lists [frame index, corner index, [dx,dy]] in strict lexicographic order by frame then corner. Both indices are zero-based. Each measured corner permits one key per frame. Offsets in reference pixels are finite binary64 numbers within ±65536 encoded as decimal strings using Rust f64 Display for exact recovery, including signed zero. Use the shortest round-tripping digits in plain decimal form, without an exponent or redundant fractional zeros.

Within each uninterrupted measured span, interpolate each corner linearly between edits and hold the nearest endpoint outside them. An unkeyed corner has zero offset. Add nonzero offsets to the original reference corner and project through that frame's raw placement. A failed projection or corrected fit yields a correction loss. `frame(i)` distinguishes an out-of-range index, a loss and a usable frame.

## Host review

Read approved bytes with `Track::read` or an absolute regular file with `Track::open`. Keep the returned immutable `Import` for review. Its digest is lowercase SHA-256 of the exact input including whitespace. It identifies bytes only. The host must independently authorize the selected footage, layer, time range and action. Recheck the live target and any file being reread immediately before applying.

Construct `Destination` from the live selection. Supply matching dimensions, the exact rate pair, the footage frame at the playhead and the available adjacent frame count. Require square pixels and aligned layers at normal speed. Choose `stabilize` explicitly. `pins(destination)` rejects any mismatch, insufficient coverage or loss. Zip its results with the host's corresponding destination layer times in order. No resampling, gap filling or implicit time shift occurs.

For overlay placement each corrected center must stay in the crop. Add origin plus half a pixel on both axes to get source edge coordinates. For stabilization check both warp directions across the entire source rectangle and map its four edge corners through the inverse motion. The host previews and applies the same reviewed result as one undoable operation.

`write()` emits compact JSON and can change the digest. `save(path)` exclusively creates a new absolute file, syncs it and returns the SHA-256 of those emitted bytes. Existing files and final-component symlinks are never replaced. Output requires hard-link support in a trusted local folder. A private file is synced and read back before publication. Cleanup after failure is best effort.
