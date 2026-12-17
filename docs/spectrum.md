# Spectral attenuation

Review [the recipe](../examples/spectrum.json) against the exact audio selection before applying. The example assumes the first 500 ms contain only room sound. Move that interval to a clean pause or omit `noise_print` if the recording has none. A voice in the print can suppress similar speech later. Audition transients and quiet passages before accepting. The settings affect the entire selection, including the print.

Use `craft_field::spectrum::Spectrum` as the typed recipe. Limit recipe bytes before decoding, call `validate()`, show the settings and selection to the artist, then call `render(&samples, sample_rate, channels, cancelled)` on a worker. Keep the buffer and settings identical for preview and application. Only install the complete successful result after checking the selection is still current. The method borrows input and returns a fresh interleaved vector. A true callback discards pending output. Cancellation is checked during input validation, between analysis windows, between synthesis windows and before return.

## Controls

Choose at least one operation. Each reduction is a positive depth in dB up to 60. Missing optional objects disable that operation. The Rust default selects only 50 Hz hum and its next two harmonics at 18 dB.

- `hum.hz` accepts 40–70 Hz. Set `harmonics` from 1 to 16, counting the fundamental.
- `noise_print.start_ms` and `end_ms` are integer times relative to the supplied buffer. The end is exclusive. Each boundary rounds up to the first frame at or after that time. Use one full analysis window or more, up to 30 seconds, entirely inside the selection.
- `bands` accepts up to 32 intervals with 0 ≤ `low_hz` < `high_hz` ≤ half the sample rate. Each interval and hum harmonic has full depth within one bin and fades linearly to unity at two bins. Overlaps take the strongest reduction.

## Render contract

Supply nonempty, finite, complete interleaved f32 frames, 1–8 channels at 8,000–192,000 Hz, up to 33,554,432 scalar samples. Headroom is preserved without clipping. Output outside finite f32 range fails the render. This offline operation requires the selection in memory. Returned audio has exactly the original length and zero frames of timeline delay (`LATENCY_FRAMES`). Processing isolated chunks changes the boundary windows and the print reference.

The radix-2 transform uses the smallest power of two N at least sample_rate / 8, with N/4 hop. At 48 kHz this gives 8,192 frames and 5.86 Hz bins. The print averages summed channel power over complete windows, including a final window ending at the selected boundary. For print power P and current power S, the linear gain is 1 − (1 − floor) × P / max(P, S), where floor is the requested amplitude gain. Zero print power leaves the bin unchanged. Strong foreground energy receives less reduction.

Each bin uses the same positive real multiplier on every channel and its conjugate. This keeps bin phase and channel relationships intact. Periodic Hann analysis and synthesis windows have a summed squared weight of 1.5 at this hop. Zero extension and trimming retain both edges. A rolling overlap buffer bounds scratch space to O(N × channels) beyond the output. The transform uses fixed traversal order and f64 arithmetic. Floating-point library results may differ slightly across platforms.
