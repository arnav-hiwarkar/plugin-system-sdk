# Three-exposure fusion

The host freezes three approved layers in short, middle, long order. Supply equal
dimensions and tightly packed, top-left row-major straight RGBA32F in the same
linear working space. The host handles permissions, ordering, colour conversion,
preview and undo. The recipe carries no handles or paths.

Deserialize [the settings](../examples/fusion.json) as `craft_field::fusion::Fusion`,
call `validate()` before acquiring layers, then call
`settings.render(width, height, [short, middle, long], cancelled)`. The callback
returns true to stop. Only success supplies `pixels`, `offsets` and `confidence`.
The latter two arrays follow short, long order.

All fields are required and unknown fields fail deserialization.

* `ev` gives strictly increasing exposure stops from −16 through 16. The renderer
  multiplies each donor by 2 raised to the middle EV minus donor EV.
* `offsets` gives two integer [dx, dy] pairs in ±4096 pixels. A positive x
  samples farther right and a positive y farther down. Missing samples contribute
  nothing.
* `radius` ranges from 0 through 16 pixels per axis around each offset. Choose
  zero for exact manual placement. Search compares up to 64 × 64 evenly spaced
  samples per candidate using mean relative RGB error capped at 0.5 per sample,
  weighted by common alpha. Candidates need eight opaque pixels' worth of
  support and half the sampled reference coverage. Confidence ranges from zero
  to one and rewards separation from the runner-up, low error and overlap.
  Fewer than two candidates yield zero. Below 0.1 the manual offset stands.
  Translation cannot correct rotation, parallax or subject motion.
* `deghost` ranges from 0 through 1. Reject a donor pixel if any channel differs
  by more than this fraction of the larger absolute normalized signal, with
  a denominator floor of 0.01. Zero demands agreement outside clipping.

An exact input channel of 1.0 is treated as a sensor clipping lower bound.
This assumption can misinterpret exact scene whites. A brighter estimate is
consistent with that bound. Motion inside fully clipped areas can therefore
escape rejection. Other values, including negative and above-white signals,
stay in linear float space. Unclipped samples receive weights proportional to
absolute input signal bounded to [0.01, 0.5]. Donor weights also scale with
alpha. Clipped reference channels recover only from estimates at least 1.0,
with recovery attenuated by the largest accepted donor coverage relative to
reference coverage. Missing evidence retains the reference. Middle alpha and
fully transparent middle pixels pass through unchanged. No tone mapping occurs.

Each plane must have 1 through 16,777,216 pixels, finite channels and alpha
in [0, 1], even for hidden pixels. The renderer requests one output buffer
of at most 256 MiB plus constant scratch. Search visits at most
2 × 33² × 4096 grid positions in fixed order. Cancellation is checked per
candidate, per 4096 validation or output pixels and before return. Allocation
failure or a nonfinite result returns an error without exposing a partial plane.
