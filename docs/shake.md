# ShakeCraft for EffectCraft

[The recipe](../examples/shake.json) gives a three-second handheld move with two accents. The first peaks at 650 ms, the second at 1660 ms. Set bed to zero for isolated impacts. Omit impulses and use bed 1 for continuous shake.

## Prepare the keys

Expose the module with `pub mod shake;` in craft-field. In a host with serde_json, pass bounded recipe bytes and a cancellation callback.

```rust
use craft_field::shake::{Plan, Shake};

fn prepare(bytes: &[u8], cancelled: impl FnMut() -> bool) -> Result<Plan, String> {
    if bytes.len() > 65536 {
        return Err("Shake recipe exceeds 64 KiB".into());
    }
    let shake: Shake = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    shake.validate()?;
    shake.bake([1920, 1080], 16, cancelled).map_err(String::from)
}
```

Both records reject unknown fields. Only impulses may be omitted. Seed is a u32. Frequency (0.1–40 Hz) counts smooth random lattice intervals per second. Four independent channels interpolate seeded values with smoothstep. Translation limits are 0–4096 px per axis, rotation 0–45 degrees either way, extra zoom 0–100 percentage points and margin 0–512 px. Bed and each gain are in [0,1].

Attack and release take positive integer milliseconds, sustain may be zero. Together they span at most 120 seconds. Each of up to 128 impulses starts relative to the first key and must fit entirely inside that span. Rise and fall take positive integer milliseconds. Smooth pulses add to bed, saturate at one, then follow the global smooth attack and release. Overlap can flatten the peak.

Call `shake.sample([1920, 1080], 650)?` for a random-access source sample. Bake accepts sides of 1–65536 px and a positive integer step no longer than 250 / frequency_hz ms. It inserts exact envelope boundaries and the final endpoint, sorts, deduplicates, and rejects more than 8192 times. Cancellation is checked per key and before handoff. For exact baked preview interpolate the plan, since the continuous curve can differ between keys.

## Apply in EffectCraft

1. Use an opaque, square-pixel, composition-sized 2D precomp with centered anchor, no parent, collapse, auto-orient, expressions or existing transform animation. Preserve source edits inside that precomp. Reserve the full shake duration including the end key.
2. At composition start time for the move plus each key's time_ms / 1000.0 seconds, write transform/position as [width/2 + dx, height/2 + dy, 0] using offset_px, transform/rotation as rotation_deg, and transform/scale as [scale_percent, scale_percent, 100]. Use floating-point centers and native subframe ticks. Reject colliding ticks. Use linear temporal and spatial interpolation.
3. Preview the crop. The first and last keys retain constant cover zoom. It bounds both inverse-rotated projections of the viewport expanded by margin and maximum translation, even between keys. Additional zoom only increases coverage. Scale over 400% is rejected. Transparent content, later edits and overshooting interpolation can expose edges.
4. For blur, offer the plan's composition settings for explicit acceptance. Set shutter_angle (0–360°), shutter_phase (negative half-angle) and motion_blur_samples (2–64). At 180° the shutter spans a quarter frame on either side. Enable layer motion blur, composition enable_motion_blur and render motion_blur. Zero angle requests no blur on this layer. Preserve existing composition settings when declining changes. EffectCraft samples the native keys across the shutter and may adapt the sample count. Other blurred layers share those settings.
5. Recheck cancellation, selection and document revision before committing the reviewed keys and accepted switches in one undoable host operation. Discard the plan on mismatch. The SDK generates data only. No render callback or playback dependency remains after baking.
