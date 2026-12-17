# Beat review in EffectCraft and FilmCraft

Use `craft_field::beats` with the selected audio. Load [the default controls](../examples/beats.json)
as `Beats` and call `validate()`. The linear threshold accepts 0.001–1 and
spacing accepts 20–2000 ms. Keep spacing shorter than the fastest expected
beat. Both search limits are inclusive integer BPM from 40 through 240.
Equal limits check a known tempo against the attacks.

## Analyze the whole selection

The caller decodes contiguous mono f32 PCM and supplies cancellation.
Use 8000–192000 Hz and blocks of 1–4096 samples. The shared
[onset detector](cues.md) limits a stream to one hour and 8192 attacks.
Discard a failed analyzer. Run the search on a worker.

```rust
use craft_field::{beats::{Beats, Grid}, cues::CueError};

fn review(pcm: &[f32], rate: u32, mut cancelled: impl FnMut() -> bool)
    -> Result<Option<Grid>, CueError>
{
    let mut scan = Beats::default().start(rate)?;
    for block in pcm.chunks(4096) {
        scan.push(block, &mut cancelled)?;
    }
    let result = scan.finish(&mut cancelled)?;
    let Some(fit) = result.estimate else { return Ok(None) };
    Ok(Some(fit.tempo.grid(rate, result.frames, cancelled)?))
}
```

Keep `result.attacks.samples()` for the complete original attack list even
when `estimate` is absent. To try new tempo limits, call
`controls.estimate(&result.attacks, result.frames, &mut cancelled)`.
Changing threshold or spacing requires new detection.

## Review and correct

Show `fit.tempo.micro_bpm / 1_000_000.0` after converting the numerator
to f64. Phase is represented by `anchor`, a beat near the middle of the
evidence, measured from sample zero. It does not identify a bar or downbeat.
`fit.alternatives()` gives half and double time in that order, sharing
this anchor. These are manual choices and can fall outside the search range.
To choose another phase or tempo, edit the anchor or micro-BPM and regenerate
the grid. A manual `Tempo` also works without a detection. Grid limits are
20–480 BPM and an anchor inside the stream.

Every grid extends through the entire selection, including silent tails.
Offsets round independently to the nearest sample, ties toward later time.
For a local correction, use zero-based marker indices and absolute sample offsets.

- Move the third beat with `grid.corrected(2..3, &[12001], &mut cancelled)?`.
- Insert before the third with `grid.corrected(2..2, &[11000], &mut cancelled)?`.
- Remove it with `grid.corrected(2..3, &[], &mut cancelled)?`.

Each call returns a new grid. Retain that grid for subsequent edits.
The final list must be strictly increasing, inside `0..frames` and at most
28,800 markers. Rebuilding from tempo discards local corrections.

Use `grid.samples()` for exact offsets and `grid.seconds()` for display.
`grid.cuts()` partitions the full stream into nonempty half-open sample
ranges, including the leading and trailing pieces. An empty grid gives one
uncut range. In EffectCraft map the approved offsets to composition markers.
In FilmCraft map each shared cut boundary once to sequence time. Account for
selection origin and retiming, and review collisions after frame snapping.
The host owns final cancellation, source revision checks and undoable apply.

## Reading confidence

The search scores 32 phase bins on up to 128 evenly distributed attacks
at up to 144,001 frequencies. It refits the best eight candidates against
all attacks, counting one attack per beat. Each match within 10% of a period
or 45 ms, whichever is smaller, contributes 1 at the center and falls linearly
to 0.5 at the edge. Confidence is twice that sum divided by attacks plus
beat slots from first to last attack. Fewer than six matches or confidence
below 0.72 gives no estimate. This heuristic measures regularity. Repeated
noise, subdivisions and syncopation can suggest a different pulse, and
changing tempo may yield no fit. Split variable-tempo material for review.
