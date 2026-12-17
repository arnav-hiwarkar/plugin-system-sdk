# Native caption and beat cues

Both editors can use
`craft_field::cues` directly. The caller owns input selection, decoding, downmix,
review and document edits. These functions perform no I/O or inference.

## Captions

Bound the selected file read to MAX_SRT_BYTES + 1 and pass the bytes to
`Captions::parse_srt`. The 2 MiB limit includes an optional UTF-8 BOM. Use LF
or CRLF, increasing positive u32 cue numbers, exact
`HH:MM:SS,mmm --> HH:MM:SS,mmm` timing and blank lines between cues.
Hours run from 00 to 99. Supply 1–8192 ordered, nonoverlapping intervals of
positive duration. Each has one or two nonblank lines of up to 256 UTF-8 bytes
each. Controls, Unicode line and paragraph separators and embedded arrows
(`-->`) are rejected. Treat text as literal Unicode, including any markup.
There is no styling, transcription, sorting or overlap repair.

Use `entries()` for review and `at_ms(ms)` for preview. Each caption exposes
`start_ms()`, exclusive `end_ms()` and `text()` with LF between lines.
[Harbor.srt](../examples/cues/Harbor.srt) switches captions at 1500 ms and
leaves a gap from 3250 to 4000 ms.

## Beat candidates

Create `Onsets::new(rate, OnsetControls { threshold: 0.5, spacing_ms: 200 })`.
Feed contiguous mono f32 PCM at 8000–192000 Hz using
`push(block, || cancelled())` with 1–4096 finite samples per call.
Call `finish(|| cancelled())` after the last block. Cancellation is checked
every 128 samples or sooner and at finish. An error discards the result.
A nonempty stream can yield silence and zero markers. Limits are one hour
and 8192 markers. The detector retains offsets and scalar state only.

An attack starts at the first absolute level at or above threshold
(0.001–1.0 linear, 1.0 full scale). Rearming requires 10 continuous ms below
half threshold. Attacks closer than spacing_ms (20–2000) are suppressed.
Both durations round up to whole samples. Sustained music can hide beats,
and isolated noise can trigger markers. There is no tempo or downbeat model.

[Footsteps.tsv](../examples/cues/Footsteps.tsv) lists impulses in 4801 silent
samples at 8000 Hz. Set each listed sample to its amplitude. The controls
above retain offsets 0, 1600 and 4800. The TSV is a test recipe only.

## Native commit

Map milliseconds over 1000 and `Markers::samples()` over `sample_rate()`
from the selected source origin using checked rational arithmetic. Account
for trims and retiming. Reject unsupported mappings, collapsed intervals,
collisions and out-of-range positions before writing. Preview editable text
layers and composition markers in EffectCraft or caption clips and timeline
markers in FilmCraft. Recheck cancellation, permission, selection and document
revision immediately before one undoable native command. Surface CueError
through translated messages. No host commands are registered by this module.
