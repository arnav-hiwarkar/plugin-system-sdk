# R07 · Shorten pauses in linked FilmCraft clips

Expose `pub mod quiet;` in craft-field. The module accepts settings and borrowed
audio and returns a proposal. FilmCraft owns decoding, review, selection and undo.
[Default settings](../examples/quiet.json) are a complete JSON object. All six
fields are required and unknown fields fail deserialization. Call
`Quiet::validate(&self) -> Result<(), &'static str>` when loading settings.

## Detection

Each nonoverlapping window spans ceil(window_ms × sample_rate / 1000) sample
frames, starting at the selection's first sample. Measure the largest absolute
sample across all channels, including the final short window. A peak at or below
`enter` starts quiet. A peak at or above `leave` excludes that entire window and
ends quiet. Intermediate levels retain the prior state, initially active.
Thresholds are linear amplitudes with 0 ≤ enter < leave ≤ 1. Finite headroom is
allowed. A quiet speaker below threshold may be cut. Audition the proposal.

Windows are 1–100 ms. Require a continuous pause of at least `min_pause_ms`
(window_ms through 60000) before trimming. Keep `after_ms` at its left edge and
`before_ms` at its right edge (each 0–10000), even at selection boundaries.
Round inward to whole sequence frames and skip empty intervals. At 25 fps a
pause from 100 to 800 ms with defaults yields a cut from 240 to 720 ms. An
entirely silent selection can yield a single cut covering the whole selection
with zero handles. Always show its extent before approval.

## Host contract

1. Bind one contiguous shared range of the selected picture and audio to a
   sequence revision, linked item IDs, source mapping, settings and track state.
   Check matching nonempty link IDs, coverage and locks. Reject unsupported
   retimes, gaps or ambiguous mappings. For source reads, verify
   `MediaSource::audio_info()` and reject `is_offline_slate()`, incomplete reads
   and decoding errors. Offline fallback audio can be silent.
2. Call `settings.start(Input { span: Span { start, end }, fps_num, fps_den,
   sample_rate, channels })`. This validates again and returns
   `Result<Planner, &'static str>`. Use absolute sequence Tick.0 bounds
   [start, end) at 254016000000 ticks/s, nonnegative, positive duration up to
   24 hours. Copy FrameRate.num and .den as i64 (1–1000 fps, denominator
   1–1000000). Use 8000–192000 Hz (u32) and 1–32 channels (usize).
3. Feed exactly `planner.expected_frames()` (u64) frames per channel, the
   ceiling of the duration in samples. Align sample zero to the span start.
   Use timeline-aligned PCM or map source offsets exactly before calling
   `MediaSource::audio(start_sample, frames, sample_rate)`. Preserve channel
   separation. Pass slices of AudioBuffer.channels as `&[&[f32]]` to
   `planner.push(planes, cancelled)` in contiguous blocks of 1–8192 frames.
   Every plane has the same length. Each push returns `Result<(), &'static str>`.
   Poll cancellation during decoding too. The FnMut() -> bool callback returns
   true to stop and runs at block entry and every 256 frames.
4. Call consuming `planner.finish(cancelled)` for
   `Result<Vec<Span>, &'static str>`. Errors invalidate the entire proposal,
   including cancellation and more than 4096 cuts. Empty success needs no edit.
   Ordered disjoint spans retain original sequence coordinates. Boundaries
   match FrameRate.tick_of(f) using ceiling division at the absolute frame
   index. Never multiply a rounded frame duration or convert via seconds.
5. Preview all affected tracks and downstream shifts. After explicit approval
   recheck the binding and cancellation. Stage cuts right to left on a copy
   with one shared EditCtx. For each span construct
   `TimeRange::from_bounds(Tick(start), Tick(end))` and call
   `filmcraft_edit::extract` once with both track IDs. This also affects
   unlocked sync-locked tracks and captions. Refuse if any such changes fall
   outside approved scope. The transcript ripple helper targets every unlocked
   track. Verify resulting links and sync, recheck the live revision and
   cancellation, then commit once as one undoable edit. Discard staging on
   failure. Never run separate picture and audio ripples.
