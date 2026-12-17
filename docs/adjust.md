# Masked RGB point curves

[Warm contrast example](../examples/adjust.json) lifts blue shadows, warms midtones and deepens contrast. Change an individual control after insertion using the editor’s native Curves controls. The host supplies the mask. A recipe carries no document IDs, pixel data, paths or authority to select a target.

## Authoring

Expose the module with `pub mod adjust;` in craft-field. Deserialize the bounded recipe into `craft_field::adjust::Curves`, then call `validate()` before admission and again on the final edited value. Serde rejects unknown fields. All four rows are required. Each row contains 2–16 pairs of whole input and output levels from 0 through 255. Inputs strictly increase. Outputs may reverse. Endpoints may move.

| JSON key | Rust field | Channel | FilmCraft parameter |
| --- | --- | --- | --- |
| points | master | Master | curve_luma |
| red | red | Red | curve_red |
| green | green | Green | curve_green |
| blue | blue | Blue | curve_blue |

Each public field is a `Vec<Point>` with `Point = [u8; 2]`. The limit is `MAX_POINTS = 16`. `Channel::ALL` follows table order. Default creates four identity lines. In this example each edit changes only the draft.

```rust
use craft_field::adjust::{Channel, Curves};

fn draft() -> Result<Curves, &'static str> {
    let mut c = Curves::default();
    let i = c.insert(Channel::Master, [128, 150])?;
    c.set_control(Channel::Master, i, [120, 145])?;
    c.insert(Channel::Blue, [64, 76])?;
    c.validate()?;
    Ok(c)
}
```

All fallible methods return `Result<T, &'static str>`. The following table gives the success type. Indices start at zero.

| Method | T or direct return | Behavior |
| --- | --- | --- |
| `validate(&self)` | `()` | Checks every row |
| `cost(&self)` | direct `usize` | Total controls, 8–64 after validation. Budget native masks and rendering separately |
| `points(&self, channel: Channel)` | direct `&[Point]` | Borrows the stored row |
| `insert(&mut self, channel: Channel, point: Point)` | `usize` | Inserts in order and returns the index. Rejects duplicate inputs and full rows |
| `set_control(&mut self, channel: Channel, index: usize, point: Point)` | `()` | Changes both coordinates without crossing neighbors |
| `remove(&mut self, channel: Channel, index: usize)` | `Point` | Returns the removed point and retains at least two |
| `normalized(&self, channel: Channel)` | `Vec<[f32; 2]>` | Divides each coordinate by 255 in f32 |
| `photo_samples(&self, channel: Channel)` | `[f32; 256]` | One PhotoCraft graph in normalized units |
| `photo_lut(&self)` | `[[f32; 256]; 3]` | PhotoCraft U8 RGB transfer indexed by channel then input level |

Edits validate the existing recipe first. Failed edits leave it unchanged.

## Native insertion

**PhotoCraft 02ef1b32b6** — Bind the RGB document, active insertion layer, revision and approved nonempty selection. Recheck them at commit. Serialize the validated recipe directly as the parameters of `layer.newAdjustmentLayer.curves`. The command creates an editable adjustment layer in one history step, copies the selection to a layer mask and clears the selection. Without a selection it falls back to reveal-all, so refuse a missing selection for a masked request. Preview on private state to preserve the live selection on cancel.

The equivalent document representation is `Adjustment::Curves` with normalized `CurvePoint { input, output }` rows for master and RGB `per_channel`, `ToneSpace::Rgb`, empty black and `pencil: false`. The command truncates fractional levels and coalesces close inputs. Whole-level pairs avoid both losses. Refuse native imports with off-grid values, extra points or unsupported modes instead of rounding, fitting or dropping data.

**FilmCraft fe6acc8768** — A fresh Lumetri effect can store the four normalized rows as `ParamValue::Curve` in the parameters above with `curves_on` enabled. Bind and attach the approved native effect masks in the same host edit. Refuse insertion if that binding cannot be preserved. Leave existing effects, keys and masks intact. This transfers editable points only. For example, FilmCraft can bypass a diagonal row with shifted endpoints that PhotoCraft holds constant outside the endpoints.

## Preview boundaries

PhotoCraft’s composer uses a natural cubic spline with constant ends and clamped outputs. For RGB U8 it rounds each channel result half up to a whole level before sampling the master. The SDK reproduces those transfer samples. Use the native compositor for selection coverage, alpha, blending, color management and other depths. The measured gray fixtures in PhotoCraft’s curves_channel_composite_tests anchor the SDK regression test.

FilmCraft’s renderer uses a monotone cubic table and applies the master first. Use FilmCraft’s own preview for that host, including its grade space and HDR range. Neither host should store a sampled table in place of editable points.
