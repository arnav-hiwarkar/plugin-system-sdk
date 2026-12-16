# Movie output belongs to the editor

A reviewed plugin produces pixels, audio or native edits. It cannot select an
executable, pass command-line arguments, request network access or choose an output
path. The optional `craft-encode` crate is for native editor exports only. No change
to the author API or to existing packages is required.

## Software AV1

Enable the host process with `CRAFT_SVT_AV1=1`. The adapter checks fixed locations
for an operator-installed SvtAv1EncApp. On macOS these are /opt/homebrew/bin and
/usr/local/bin. On Linux they are /usr/bin and /usr/local/bin. No shell or PATH
search is used. Requesting an unavailable encoder fails explicitly. The default
preset is 9. Set `CRAFT_SVT_PRESET=8` to retain screen-content tools for graphics.
Other preset values fail. This adapter does not install or bundle the tool.

Construct one `Svt` per output track. Provide limited-range 4:2:0 planes in Y, U, V
order with `planes`. The 10-bit path takes little-endian words. Pass the signal's
primaries, transfer and matrix. The input must have even dimensions from 64×64
through 8192×4320, positive rational frame rate up to 240 fps, key interval 1–10000
and one-pass VBR 1–100000 kbps or integer CRF 1–63. The encoder may impose further
restrictions. A container's bit depth alone says nothing about source precision.

The helper receives only numeric settings and raw planes. A reader thread checks
IVF framing and sequential timestamps, drops delimiters and returns presentation-order
temporal units. The host writes MP4 samples, sync flags and audio. Drain each batch,
including `finish`, then **replace the provisional sample entry** using the final
`av1c()` before finishing MP4. The initial record lacks the sequence header.
Unexpected sizes, discontinuities, changed sequence headers, missing pictures or a
failed child abort export. Limits are 32 MiB per packet, 96 MiB queued payload and
256 outstanding pictures. These are host queue limits, not a cap on codec memory.
Attach the native stop flag with `set_cancel`. The shared EncoderPipe owns and
reaps the helper even if a reader fails or an export is abandoned. It observes
cancellation during an active write or final flush. Each picture write and the
final flush has a 60-second deadline independent of rendering time. A job with
an unusually expensive final drain may need a different encoder. The helper
only handles video. No project path or plugin-supplied argument crosses the pipe.

## Rendering and hardware video

EffectCraft can separately request GPU compositing and hardware H.264 output. Its
optional macOS adapter pipes raw planes to an installed fixed-location FFmpeg
VideoToolbox encoder, with software fallback disabled. FilmCraft uses its native
platform encoder registry. Actual support varies by device and format. Inspect
each export report. GPU conversion counts do not imply every effect ran on GPU.
PhotoCraft has no dependency on the video encoder.
