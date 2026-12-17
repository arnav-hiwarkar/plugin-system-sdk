# Convex layer bake

Use `craft_field::bodies::{Settings, Body, HZ}`. Freeze the selected layer IDs and
their geometry at the review frame in a stable order. Call
`settings.bake(&bodies, &|| cancelled()) -> Result<Bake, &'static str>`.
Settings and Joint are strict serde records. The host supplies Body separately.
See [settings for two layers](../examples/bodies/Pendulum.json).

Use composition pixels, positive Y down, clockwise degrees. Body.position is
the layer pivot. Body.vertices is a perimeter of 3–16 strictly convex points
in either winding, relative to that pivot after scale and before rotation.
For a rectangle subtract the local anchor from each corner and apply signed
scale. Reject unsupported parents, skew and perspective before baking.
Body.velocity specifies centre of mass px/s and spin specifies degrees/s.
Use mass 1, zero velocity and spin for ordinary layers. Set pinned for a
stationary collider. Supply zero velocities for pins.

Bake.samples is time-major. Each sample contains tick and poses in input order.
Write linear Position and Rotation keys at start + tick / HZ seconds, preserving
unwrapped degrees, unrelated channels and keys outside the interval. Skip pins.
Use the host's rational time conversion. Reject a bake that would exceed the
composition or collapse distinct keys. Emit markers for Bake.events in order,
with a and b resolved through the frozen ID list. None means floor. Recheck
selection, transforms, geometry, timing and document revision before one undoable
write. Discard on cancellation or error.

## Controls and limits

- Use 1–16 bodies with at least one movable body. Positions and floor are
  within ±1,000,000 px. Local vertex and anchor components are within
  ±32,768 px. Use edges at least 0.01 px long and area at least 0.01 px².
  Mass ranges from 0.001 to 1,000,000. Initial rotation is within ±1,000,000°,
  velocity components within ±100,000 px/s and spin within ±3,600°/s.
- Steps run at 120 Hz for 1–1,200 ticks. Stride is 1 through steps. Both the
  untouched start and the exact final tick are always present. Stride changes
  key density alone. Gravity components are within ±100,000 px/s².
  Force is the peak horizontal force (0–100,000 mass·px/s²), sampled from
  the unsigned 32-bit seed, selection index and tick. Bounce and friction
  range from 0 to 1. Impacts below 10 px/s have zero restitution.
- Each of up to 16 joints links distinct zero-based slots with at least one
  movable end. The distance between local anchors is constrained to length
  (0.01–1,000,000 px). For the example, pin layer 0 and place layer 1 so its
  upper anchor starts 240 px to the right of the pin.
- The solver uses semi-implicit Euler integration and six passes of joint,
  SAT polygon and floor constraints per tick. Contact impulses include
  angular inertia and Coulomb friction at one representative point. Events
  record first contact per uninterrupted run starting at tick 1. Sort order
  is tick, first index, then floor before ascending partner indices. More
  than 2,048 events fails the bake. Cancellation is polled each pass.
- Discrete contacts can miss fast crossings. Tight stacks or incompatible
  joints may retain error. Keep travel per tick small relative to the thinnest
  collider and review dense samples before reducing key counts. Replay uses
  fixed iteration order on the same target. Platform trigonometry can differ.
