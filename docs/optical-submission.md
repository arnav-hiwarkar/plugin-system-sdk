# Optical submission

The renderer counts physical dispatches after folding grain into final stores.
On an adapter opened with mappable primary buffers, pointwise chains and even
ping-pong schedules finish in the private upload. Mapping that buffer for
readback avoids one allocation and one copy of 16 bytes per pixel (up to
32 MiB). Odd ping-pong schedules and other devices retain staged readback.
A schedule disagreement discards the proposal.

A validated chain shares up to four immutable tables within its submission.
Raster and CRT use their scan inputs, contour uses the axis length and scaled
palette, and aperture uses the iris geometry. Float inputs compare by bits.
Scale and dimensions stay fixed for the call. Each unique table is filled
once and unmapped once. No new state survives the call.

The renderer still clears retained scratch in the submission and returns it
to the pool only after successful readback. Cancellation, admission limits,
shader math and CPU fallback are unchanged.

## Verification pending

Run the scheduling and table regressions and the explicit resident-chain
GPU check on integrated Metal and staged Vulkan. Compare CPU bits, inspect
the cleared scratch tail and exercise cancellation. Measure warm frame time,
allocation count and copy bytes against e74169a for repeated contours,
bloom with grain and an odd lens chain. The byte saving above is calculated
from the buffer layout. No timings or hardware results are available yet.
