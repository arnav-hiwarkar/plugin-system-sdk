# Repeating paint and relief

Contributions 12 and 49 share a seeded field. The original example produces mint islands over transparent blue. Raise the low colour's alpha to one for opaque material, or keep it at zero for a cutout. Increasing the threshold shrinks the islands. Increasing feather softens their edges without changing the height map.

## Controls

Deserialize the complete object as `Pattern` and call `validate` before offering a preview. Unknown keys are rejected. All decimal values must be finite.

| Field | Meaning and inclusive limits |
| --- | --- |
| `seed` | Unsigned 32-bit integer. Save the chosen value with the effect. |
| `cells` | Two integers from 1 to 256 for horizontal and vertical lattice counts per repeat. |
| `detail` | 0 to 1. Each of two finer layers doubles frequency and multiplies amplitude by half this value. |
| `threshold` | 0 to 1. Height at the midpoint of the paint blend. |
| `feather` | 0.005 to 0.5. Half-width of the smooth transition in height units. |
| `relief` | 0 to 1. Height scale for normals in unit tile coordinates. Zero gives a flat normal. |
| `low_linear_srgba`, `high_linear_srgba` | Four numbers each from 0 to 1 in red, green, blue, alpha order. |

Each layer hashes its four surrounding lattice points with both indices wrapped. Cubic interpolation has zero slope at either end of each interval. The weighted height and its first derivatives therefore join continuously at repeat boundaries. Normals use the analytic derivatives of that same height. Pixel centres straddle the join, so the last column and the first represent adjacent samples. Duplicating an edge would introduce an extra sample.

## Editor integration

1. Keep one period in pixels and a document-space anchor. Subtract the anchor from the requested rectangle's top left to get the signed origin. Pass the same period for all crops. A side can span 1 to 65,536 pixels. Negative origins wrap. Show a two-by-two repeat over a checkerboard to inspect joins.
2. Call `render_region(period, origin, size, output, cancelled)` with exactly width times height texels in row-major order. For a scanline use `render_row(period, origin, output, cancelled)`. Both dimensions must be positive. Split large work into requests of at most 1,048,576 texels. Each texel holds eight floats, so a 128 by 128 preview block uses 512 KiB. The renderer allocates no heap storage and evaluates twelve corner hashes per pixel. Very small periods can undersample fine detail. Use a filtered higher-resolution preview where needed.
3. Treat `linear_srgba` as straight linear-light sRGB with linear opacity. Convert RGB to the document's working space and premultiply once if required. Preserve zero-alpha RGB in straight storage. Apply the display transfer only for viewing. Height is scalar data in [0, 1]. Normals are signed unit vectors with X right, Y down and Z outward. Flip Y for an upward convention and map each component with half its value plus 0.5 for unsigned storage. Keep height and normals out of colour management, including under transparent paint.
4. Cancel superseded edits. The callback runs before each group of at most 64 pixels in a row and once before success. Validation failures leave the destination unchanged. Cancellation can leave a partial result. Discard that staging buffer and reject stale generations before display. On Apply, verify the target and authorization again and commit all selected maps together as one undoable change. Cancel leaves the document untouched.
