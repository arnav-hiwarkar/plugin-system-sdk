# R05 · Planar emitter

Expose the module with `pub mod emitter;` in craft-field. Import settings as
`craft_field::emitter::Emitter`. Validate on edit and freeze the settings,
source revision and composition mapping when preparing a preview or bake.

```rust
use craft_field::emitter::{Emitter, Mask, HZ};

let settings = Emitter::default();
let cancelled = || false;
let plan = settings.prepare(None, &cancelled)?;
let poses = plan.seek(HZ / 2, &cancelled)?;
for pose in poses {
    // pose.id: u32, pose.position: [f32; 2], pose.radius and pose.opacity: f32
    // Multiply x by canvas width and y by canvas height. Clip outside the canvas.
    // Radius is in output pixels. Multiply sprite alpha by opacity.
}
let events = plan.events(); // &[Event]
let end = plan.end_tick(); // u32, inclusive, last death
```

For `Geometry::Mask` pass `Some(Mask { width, height, alpha: &alpha })`
where dimensions are usize and alpha is row-major u8 coverage of the selected
source mapped to the composition. Freeze a single frame. Selection probability
is proportional to alpha, with births at texel centers. A transparent source,
a missing mask or a mask supplied for another geometry is an error.
No source reference survives preparation. Rebuild when the snapshot changes.

## Settings fixture

```json
{
  "seed": 41,
  "geometry": {"Line": {"from": [0.25, 0.8], "to": [0.75, 0.8]}},
  "burst": 8,
  "rate": 48,
  "duration": 240,
  "lifetime": 180,
  "velocity": [0.0, -0.65],
  "jitter": [0.18, 0.1],
  "acceleration": [0.08, 0.6],
  "drag": 0.4,
  "radius": 3.5
}
```

Other geometry values are `{"Point":{"at":[0.5,0.5]}}` and `"Mask"`.
Coordinates run from the upper left [0,0] to lower right [1,1].
Velocity and independent symmetric jitter use canvas fractions per second,
acceleration uses fractions per second squared, drag uses inverse seconds.

## Schedule and limits

Use integer ticks at 120 Hz. For a frame at nonnegative local time t seconds,
take floor(t × 120). Render nothing after end_tick(). A burst starts at zero.
When rate is positive, additional births occur at floor(n × 120 / rate) for
n starting at zero, strictly before duration. IDs count from zero, burst first.
Particles live on [birth, birth + lifetime) and fade linearly to zero. Motion
solves dv/dt = acceleration − drag × v. Seek recomputes from the original
spawn, with no accumulated integration error or mutable random state.
Reproducibility is for the same build and platform.

Events sort by tick, then Kind::Death before Kind::Birth, then ascending id.
For forward playback consume (previous, current] and include zero at startup.
Scrubbing can query poses without firing playback callbacks. Discard cancelled
results and retry with a fresh cancellation token. Both methods take
`&dyn Fn() -> bool` and return `Result<_, &'static str>`.

- Duration and lifetime each span 1–960 ticks. Burst and rate each span
  0–4096. Total births must be 1–4096 with at most 16,384 particle seconds.
- Use finite velocity and acceleration components within ±8, jitter 0–8,
  drag 0–20 and radius from 0.25 through Drift::radius_limit(total births).
- Masks allow 1–8192 pixels per side and at most 4,194,304 pixels. Preparation
  uses up to 16 MiB of temporary cumulative weights and polls at least once
  per 1024 texels. The plan keeps at most 4096 spawns and 8192 events.
- Seek returns at most 4096 poses ordered by id and polls per live particle.
  Stream one frame at a time. Hosts must budget their own output and undo data.
