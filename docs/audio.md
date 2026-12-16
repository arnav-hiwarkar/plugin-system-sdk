# Process a local WAV

From the kit root, choose a PCM16 recording and an unused destination.

```sh
craft-ext audio examples/audio/voice.json --input take.wav --output take-voice.wav
craft-ext audio examples/audio/echo.json --input take.wav --output take-echo.wav
```

[Voice](../examples/audio/voice.json) rolls off rumble, compresses peaks, adds makeup gain and hard clips at −1 dBFS. Reduce the gain if clipping sounds harsh. [Echo](../examples/audio/echo.json) softens the top end of the entire signal and repeats every quarter second. Add silence to the input to hear the tail beyond the last note.

The same JSON opens in the local FilmCraft build under **Clip → Audio Chain…**. Select
a normal-speed, file-backed audio clip on a mono or stereo track without Remix. Review
the steps before allowing a two-second private waveform preview. Apply copies the stages
into a native clip effect for playback and export. Undo removes the edit. A seek can
rebuild up to ten seconds of history, so long tails can differ from uninterrupted playback.
The chain is a separate data file, outside the .craftplugin package catalog.

The command-line processor works directly on PCM16. The command reads regular files, refuses existing outputs and writes a fresh WAV with the same frame count, rate and channel count. Metadata, cue points and other ancillary chunks are dropped. Samples are rounded to signed 16-bit with saturation and no dithering.

Use little-endian RIFF/WAVE with a single standard 16-byte PCM format chunk before a single nonempty data chunk. Mono and stereo at 8,000–192,000 Hz are accepted. Limits are 65 MiB per file, 1,024 chunks and 33,554,432 individual samples (about 5 min 49 s at 48 kHz stereo). The CLI holds the WAV in memory.

## Version 1

Use a JSON object with `version` set to 1 and a `stages` array of 1–12 objects. Each stage has a single case-sensitive key and all listed parameters are required. The CLI caps JSON at 16 KiB. Apply a similar byte limit before deserializing elsewhere.

| Stage | Parameters | Behaviour |
| --- | --- | --- |
| Gain | db −96 to +24 | Amplitude gain in dB |
| HighPass, LowPass | hz ≥ 1 and strictly below half the sample rate | Complementary one-pole filters, independent per channel |
| Compressor | threshold_db −80 to 0, ratio 1 to 40, attack_ms 0.1 to 500, release_ms 1 to 5000 | Hard knee, shared frame peak, exponential gain smoothing, no lookahead |
| Echo | delay_ms 1 to 2000, feedback −0.95 to +0.95, mix 0 to 1 | Delay rounded to nearest frame, independent channels, linear dry/wet mix |
| Clip | ceiling_db −60 to 0 | Symmetric sample clipping relative to full scale |

All echo lines together may store up to 1,048,576 samples (8 MiB). A compressor can pass short transients. Clip limits sample peaks only.

## Process blocks in Rust

Use `craft_field::audio` or its re-export under `craft_plugin_review::recipe::audio`. Prepare a processor outside the audio callback. Each stream owns its state. Feed complete interleaved frames in order, up to 4,096 frames per block.

```rust
use craft_field::audio::{Chain, Format, Pcm, Stage};

fn process(samples: &mut [f32]) -> Result<(), &'static str> {
    let format = Format::new(48000, 2)?;
    let chain = Chain { version: 1, stages: vec![Stage::HighPass { hz: 85.0 }] };
    let mut stream = chain.prepare(format)?;
    for block in samples.chunks_mut(512 * format.channels()) {
        stream.process_block(&mut Pcm::new(format, block)?)?;
    }
    Ok(())
}
```

PCM accepts finite f32 samples with full scale at ±1 and allows headroom. Processing uses f64 internally and saturates at finite f32 endpoints on return. Block processing uses no heap allocation, I/O or locks. Call `reset` between unrelated clips outside the callback since it clears all delay storage. No real-time deadline has been measured.

For a single offline buffer, use `chain.render(&mut pcm, || !cancelled())`. The callback runs before preparation and after each group of up to 256 frames. Returning false stops work with an error. Discard the partially processed buffer on cancellation. Streaming callers can stop submitting blocks and discard the processor.
