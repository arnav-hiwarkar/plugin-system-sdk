# R09 · Manual frequency separation in PhotoCraft

[Editable settings](../examples/retouch.json) are original example values for
a manual brush pass. Start with the detail radius just wider than the texture
to keep. Increase tone smoothing to even out larger patches. Set texture gain
to 1 to retain fine detail, below 1 to soften it or above 1 to accent it.
A smoothing value of 0 with gain 1 leaves visible selected pixels unchanged.

## Host contract

1. Parse the strict Retouch object and call cost(width, height) before reading
   pixels. Reject unsupported formats, missing selection or missing paint.
   Bind approval to the source layer, document revision, rectangle, color
   profile, selection, paint and settings. Supply only the agreed rectangle
   of straight RGBA8 in one working space. Use zero placeholders for excluded
   pixels. Never fetch extra borders, other layers or external resources.
2. Pass immutable row-major source, selection and painted mask to render.
   Selection and mask are separate 8-bit planes. A zero selection forbids
   sampling. A zero paint value lets selected neighbors contribute while
   leaving the local adjustment hidden. For full coverage provide an explicit
   full mask. Use the same rectangle for preview and final rendering.
3. Copy each borrowed row into a private proposal for a separate native layer
   with an editable mask. RGB is the full correction. Initial mask coverage
   is round(selection × paint / 255). Excluded and transparent centers emit
   transparent black and zero coverage. Keep the original selection as the
   coverage ceiling when repainting. Do not multiply the initial mask twice.
4. Use alpha-preserving replacement within the source layer's compositing
   context. Interpolate straight RGB from source to correction by mask / 255
   and keep source alpha exactly. Ordinary source-over can increase partial
   alpha. If this blend is unavailable, reject the operation. Keep the source
   untouched. On any error, cancellation or changed binding discard every
   staged row. Recheck before committing the layer and its mask in one undo
   step. This kernel supplies no native document access or commit.

## Filter and admission

Each clipped square mean weights samples by selection × source alpha in
the supplied RGB encoding. For small mean L and broad mean B, the result is
L + tone_smoothing × (B − L) + texture_gain × (source − L), rounded and
clamped once per channel. Radii in pixels satisfy 1 ≤ detail < tone ≤ 256.
Smoothing spans 0–1 and gain spans 0–2. No automatic detection or donor reads.

Each axis is limited to 65,536 pixels and the rectangle to 64 Mi pixels.
Two rolling column arrays and one RGBA plus mask row use 69 bytes per
column of heap payload. Each window adds and removes each row at most once,
with one additional center read per pixel. Work is linear in area. Budget
the host's input (6 bytes per pixel), staged output (5 bytes per pixel),
allocator overhead, undo and native conversion separately. Cancellation is
checked before allocation, at most every 256 columns during source scans,
before each staging callback and after the last row. Keep callbacks bounded.
