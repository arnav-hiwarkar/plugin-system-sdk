# Contribution 14 · Blend two approved planes

[Screen at 65%](../examples/mix.json) is an original settings example for PhotoCraft and EffectCraft. Deserialize as `craft_field::mix::Mix` and call `validate()` before reserving scratch. Both fields are required. Unknown fields, unknown modes and strengths outside [0, 1] fail during decoding or validation. The host chooses both inputs, placement, mask and destination.

## Host contract

Resolve the approved backdrop and source into the same linear RGB space and pixel grid. Supply packed top-down premultiplied `[f32; 4]` RGBA. RGB may be signed or exceed alpha or one. All channels must be finite. Alpha and optional scalar mask coverage must be in [0, 1], even for masked-out pixels.

Use `Bounds { origin: [left, top], size: [width, height] }` in document pixels. Each dimension is 1 through 65,536. The exclusive right and bottom must fit i32. Call `approved.pixels()?` to budget up to 16,777,216 pixel pairs per call. Each input carries its own bounds. A different origin, shape or sample count fails. No implicit cropping, offsets, padding or resampling occur. The output slice covers the approved rectangle in the same order.

```rust
use craft_field::mix::Plane;

recipe.process(
    approved,
    Plane { bounds: base_bounds, samples: base_rgba },
    Plane { bounds: source_bounds, samples: source_rgba },
    mask, // Option<Plane<'_, f32>>
    &mut scratch,
    || cancellation.is_cancelled(),
)?;
```

One pass visits each pixel pair once, with constant temporary storage and no heap allocation. Budget 16 bytes per output pixel plus 32 bytes of inputs and 4 bytes if masked. For large images use aligned bands and impose a total job budget before processing. Cancellation is checked before each block of up to 256 pairs and after the last block. Any failure, including nonfinite output, invalidates the entire staged result across all bands.

- **PhotoCraft** — Decode straight pixels using the document profile before premultiplying. Hidden straight RGB under zero alpha contributes zero. Resolve selection and any approved mask into a single coverage plane and apply it once. Refuse a destination that cannot represent required emission or HDR. Recheck layer, selection, mask and document revisions before a single undoable commit.
- **EffectCraft** — Bind both layers at the approved frame, transforms and render scale. Preserve existing premultiplied emission. Use the same recipe and plane order for preview and final output. Recheck the grant and frame revisions before publishing. In both editors invalidate staged results on cancellation or changed bindings.

## Blend equations

Scale source RGB and alpha together by strength times coverage (default coverage 1). Write the scaled source as (S, a) and backdrop as (B, b). Output alpha is a + b(1 − a). Zero weight copies the backdrop. For positive alphas, per-channel RGB is

    B(1 − a) + S(1 − b) + ab F(B/b, S/a)

| mode | F(x, y) for straight linear channels |
| --- | --- |
| source_over | y |
| multiply | xy |
| screen | x + y − xy |
| overlay | 2xy for x ≤ 0.5, otherwise 1 − 2(1 − x)(1 − y) |
| difference | absolute difference |
| darken | minimum |
| lighten | maximum |
| add | x + y |

The kernel evaluates the premultiplied products directly in f64 and rounds to f32 without RGB clipping. If either alpha is zero, every mode uses B(1 − a) + S. A zero-alpha source adds its weighted light without adding coverage. Backdrop emission passes through the uncovered fraction of the source. Two zero-alpha emitters sum and stay at zero alpha. The regression fixtures use original synthetic samples.
