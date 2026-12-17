# Regional tracking on the CPU

The host owns authorization, cancellation, frame order and timestamps. Check the grant and revision before each read. Stream one fixed approved crop at a time through `Plane::new(width, height, &luma)` with packed 8-bit rows and dimensions 11–16384. Use the same luma conversion throughout. Pixel centers start at (0, 0), with x right and y down.

1. Pick a textured 11×11 feature. Call `Tracker::start(plane, [x, y], radius)` for the tracker and manual reference sample. Allow 5 pixels of template margin plus expected travel inside the approved crop.
2. Call `advance` once per adjacent frame. Each search checks up to (2r + 1)² integer positions around the previous integer peak, with r in 1–16. At most 512 searches per tracker, including losses. Each candidate uses 121 samples. No frame history is retained. Budget all tracks together and drop the tracker when access ends.
3. Save each outcome with its source tick. Stop on loss. Mark the gap and call `reanchor` with a reviewed center to resume from a new template. Keep reanchors separate from sparse artist offsets. Interpolate offsets only within valid spans. Pass them to `Sample::placement` or `stabilization` for the corrected location or forward frame translation. Convert crop coordinates to native units before baking.
4. For four pins, run four trackers in clockwise order on the same frames. `corners` returns corrected positions or rejects a missing or folded quad. Each point uses its own translation. For perspective, use the host's fitted model, project reference corrections through it, check denominators and invert the validated transform once. Preserve model, inliers and fallback state.

Confidence is a heuristic. A match needs normalized correlation ≥0.75 and a lead ≥0.15 over peaks beyond its immediate neighborhood. Exact adjacent ties also fail. Low contrast patches are excluded. Subpixel refinement uses a local parabola where neighbors exist. Repeated texture, crop boundaries, rotation, deformation and cuts can still produce false matches. Review before applying.

Keep the source digest, crop origin, scale, pixel aspect, clock, reference, region revision, luma interpretation and solver version with each solve. Reuse corrections only on compatible reference planes. A solve grants no write access.
