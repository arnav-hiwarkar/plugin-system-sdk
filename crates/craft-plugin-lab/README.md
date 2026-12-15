# Offline plugin lab

Run `cargo run -p craft-plugin-lab --example demo` from the kit. These are local
Rust workloads on synthetic inputs. No package, guest execution, editor integration
or installed qualification is involved. Links refer to the sibling plugins-home
checkout and its [proposed roadmap](../../../plugins-home/docs/system/plan/design/ARCH.md).
The rows below motivate experiments. None earns product coverage.

## Beacon · EffectCraft

For editor use, `beacon::Flare::apply` operates directly on associated linear RGBA at native resolution. The anchor can be animated. A zero search radius gives manual placement. A positive radius follows the brightest qualifying point in that frame near the anchor. A missing peak leaves the frame unchanged. Radius, tint, intensity, a ring and an angled streak control the additive light. A coverage mask is optional. This uses bounded analytical falloff independently of the fixed Glow recipe.


Pass the previous center and this frame's mask to `beacon::follow`. Within eight
pixels the brightest point above the threshold wins, then nearest, then raster
order. A missing peak refuses. A warm radial core feeds the kit CPU Glow renderer.
The 8-bit mask gates the final additive light including the halo. Tracking continues
under a closed mask. Inputs are opaque linear RGBA, RGB in 0–16, up to 512 × 512.

[AE004](../../../plugins-home/docs/system/plan/design/coverage/coverage.tsv#L76)
and [AE028](../../../plugins-home/docs/system/plan/design/coverage/coverage.tsv#L58)
need families 2, 3, 6, 9 and 10 for this slice. The SDK needs color-aware frames,
clocked track samples, bounded replay and mask coordinates. EffectCraft must
resolve transforms, bind frames and masks to occurrence revisions, invalidate
stale tracks on trims or edits and reproduce the composite on seek. This tracker
cannot solve planes or distinguish competing highlights by identity.

## Dialogue · FilmCraft

`dialogue::propose` takes two aligned mono mic streams and borrows the uninterrupted
mono master (48 kHz i16, 0.5–600 seconds, whole 100 ms windows). Video starts left.
A challenger needs RMS ≥512 and more than 1.5 times the current energy for three
consecutive windows. Ties and silence reset evidence. Cuts take effect at the next
window boundary and leave at least five windows per shot, including the tail.

[PR015](../../../plugins-home/docs/system/plan/design/coverage/coverage.tsv#L107)
needs SDK clocked PCM and reviewable evidence plus an atomic edit proposal
(families 10 and 1, T6). FilmCraft must validate sync, angle assignments, frame
boundaries, handles, locks and revisions, then apply video cuts with one undo
preserving master routing and sample alignment. Mic activity assumes isolated
speakers and cannot identify voices in a shared recording.

## Mend · PhotoCraft

`mend::repair` accepts an RGB8 scan (3–1024 pixels per axis), known damage and a
binary write selection. Up to 4096 selected defects use clean 3 × 3 donor patches
within ±8 pixels per axis on the immutable scan, including outside the selection.
Squared RGB error on intact neighbors ranks donors, then distance and raster order.
Fewer than three intact neighbors or no donor refuses the entire repair.

[PC035](../../../plugins-home/docs/system/plan/design/coverage/coverage.tsv#L256)
needs SDK metered tile reads, color fidelity and protected writes (families 2
and 3, T3 for supplied selection). PhotoCraft must freeze scan, damage and
selection revisions, stage cross-tile donors, reject stale results and composite
once with undo (PC-G8). This local search assumes labelled damage and cannot
recover texture available only in distant tiles.

All three still require explicit Enable bound to native selection (A5), resource
limits and cancellation in the host, and installed editor tests before release.

## Six additional workloads

Run the same demo to exercise all nine. The [workflow designs](../../../plugins-home/docs/system/plan/design/NINE.md)
identify who supplies the input, what an author writes, what can fail and what to test on adoption.

| Workload | What the local test exercises | Boundary |
|---|---|---|
| [Scene](src/scene.rs) | Depth ordering and changes to lighting and materials | Fixed pinhole view, triangles, no textures |
| [Swarm](src/swarm.rs) | Seeded simulation, replay after seek and shutter sampling | Prescribed velocity field, no fluid solver |
| [Temporal](src/temporal.rs) | Denoise static samples, stop at motion or a cut | Explicit adjacent frames, no optical flow |
| [Grade](src/grade.rs) | Colour matrix and highlight shoulder | Linear Rec.709, premultiplied RGBA |
| [Brush pack](../craft-brush-pack/README.md) | Pressure-sensitive presets shared across two mask users | In-memory coverage only |
| [Portrait](src/portrait.rs) | Editable tone and detail gains, exact reset | RGB8 and fixed radius |

The [guest experiment](../../experiments/tile/README.md) separately compiles Grade as a Rust Wasm module.
