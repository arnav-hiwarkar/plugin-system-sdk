# PhotoCraft mask recipes

[Highlights](../examples/matte/highlights.json) replaces a layer mask with a soft highlight key. Linear luminance 0.55 gives half coverage on an opaque pixel. [Remove selection](../examples/matte/remove-selection.json) subtracts selected coverage from an existing mask. [Load mask](../examples/matte/load-mask.json) copies raw mask coverage into the selection while preserving the layer. These are settings objects for the host to deserialize as `craft_field::matte::Matte`. Call `validate()` before allocating a preview.

## Coverage

Supply straight RGBA for luminance or alpha. Resolve the profile in the host. Both encoded sRGB and Display P3 use the sRGB transfer curve. The module decodes each channel once and uses the corresponding linear Y coefficients from the optics model. Encoded samples must be in [0, 1]. Linear inputs accept finite extended RGB and clamp Y after summation. Alpha, mask and selection strengths must be finite in [0, 1].

A null range passes the source value through and requires zero falloff. An inclusive ordered pair in [0, 1] gives full coverage inside. Outside, coverage drops to zero over the falloff distance in source units using cubic smoothstep. Zero falloff gives a hard edge. Inversion complements that result. Luminance then multiplies by alpha once and skips hidden RGB at zero alpha. An inverted alpha source deliberately selects transparent pixels. Selection and existing mask sources read their own planes independently of layer transparency.

| Operation | Destination | Result for generated coverage g and old mask m |
| --- | --- | --- |
| replace_mask | Layer mask | g |
| add_mask | Layer mask | max(m, g) |
| subtract_mask | Layer mask | max(0, m − g) |
| intersect_mask | Layer mask | min(m, g) |
| load_selection | Document selection | g |

With `limit_to_selection`, interpolate from the old destination to the result using current selection strength. This requires the current selection and, for a mask edit, an existing mask. Leave this off when directly copying selection strengths to avoid weighting them again. Missing required planes fail. A mask combination always requires an existing mask.

## Native adapter

Use the profile resolution in PhotoCraft's portrait commands. Map integer sRGB and Display P3 to `Profile::Srgb` and `Profile::DisplayP3` when reading encoded pixels. For embedded linear sRGB float use `LinearSrgb`. Only use `LinearDisplayP3` for verified linear P3 data. Refuse unknown profiles for luminance. The optical renderer premultiplies its working buffer, so take straight inputs before that step.

Read aligned document bands with `read_rgba_into` and fallible single-channel region reads. As in channel commands, pass the raw `LayerMask.surface` including sparse defaults. Keep density, feather, linked and enabled flags intact. Snapshot the selection, profile, layer and mask generations along with the document revision.

Pass a `Span { profile, rgba, selection, mask }` to `recipe.process(span, &mut scratch, || cancelled())`. Use an empty RGBA slice for plane-only work. All supplied planes match the output length of 1 through 65,536 samples. Split wider bands and bound total document work in the host. The kernel allocates nothing and polls before each 256-pixel block and at completion. Discard the entire staged edit on any failure, cancellation, scratch read error or stale snapshot. Quantize once at the destination. Follow PhotoCraft's empty selection convention and commit only the requested destination in one undo step.
