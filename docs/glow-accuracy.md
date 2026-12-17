# Glow accuracy

Static review against SDK 4301308. The checks below are a test plan. No build, shader validation, device run or timing was performed.

## Contract

The CPU reference uses associated linear RGBA, finite RGB in ±65504 on input and alpha in [0,1]. Negative channels can affect Bloom and SoftGlow luma. Only positive color emits. Bloom spreads excess through a clipped, normalized box. SoftGlow spreads gated color through a normalized tent. Diffusion uses positive channels and exponential tails that lose energy off-frame. Aureole uses perceptual Diffusion, with a 65504 ceiling on positive unassociated values before encoding. None of these effects expands alpha. Strength mixing clears hidden RGB even at zero Strength.

In Stack rendering, a direct backend proposal for any chain containing Bloom, SoftGlow, Diffusion or Aperture must match the entire CPU result bit for bit before Strength. Explicit Comparison checks every chain. Missing, malformed, nonfinite, alpha-changing or mismatched proposals leave the CPU result in use. Cancellation returns an error. An accepted proposal still costs a CPU render. Direct non-glow callbacks remain trusted for visible RGB.

The buffer shader rounds luma, knee, normalization and tint operations explicitly. Its f32 sums can differ from CPU f64 rolling sums. Perceptual HDR powers and tiny tails can also differ across devices. Raw shader output has no universal error bound.

## Verification matrix

Run scalar and parallel CPU variants, then Metal and Vulkan separately. Record adapter, dimensions, scale, primaries, accepted flag, first differing pixel and peak absolute channel error. Require a real proposal for hardware parity cases. Count a decline separately from a mismatch.

| Case | Inputs and required observation |
| --- | --- |
| Sparse | One emitter at first, center and last pixel on a dark nonblack ramp. Include 1×49, 65×1 and 33×17. Check clipped box and tent areas, nonzero neighbor light, preserved alpha and signed base. Run sparse_hdr_glow_matches_before_strength. |
| Aureole | Run both aureole_* device checks. Add fractional alpha, HDR above one, thin edges and a single dot on a ramp. Compare linear and perceptual scans at scales 1, 0.375 and 0.1. Require exact delivered pixels even when raw HDR differs. |
| Boundaries | Radii 1 and 96, knee zero and 0.25, luma at threshold and one float step either side. Check inclusive hard SoftGlow, zero Bloom excess at hard equality, no light from transparent HDR and no clipping to display white. |
| Mixing | Rec.709, P3, Rec.2020 and ACEScg. Alpha 0, 0.25 and 1. Strength 0, 0.375 and 1. Compare decoded, indexed and cached mixes. Repeat at 512×513 across parallel batches. Include Bloom then Grain. |
| Failure | Run glow_proposals_require_the_whole_plane_before_strength. Inject a last-pixel one-bit error, changed alpha, hidden RGB, NaN and short or long planes. Also decline on busy device, excess work and loss. Cancel during upload, comparison and remix. Discard cancelled buffers. |

## Editor boundaries

- EffectCraft comparison bypasses resident rendering. Its separate linear Bloom and SoftGlow texture path has no CPU comparison per frame. Its sparse fixture checks absolute RGB error below 0.000002 and equal alpha on those cases only. Repeat with device input and require no intermediate readback. Aureole has no resident pass.
- FilmCraft offers comparison during optical review. Ordinary clip application supplies no comparison and uses CPU optics. Check the same frame, scale and keyed Strength through export.
- PhotoCraft checks RGB8 drafts after conversion and high-depth drafts in linear pixels. The draft API skips an extra CPU pass during interaction. It requires separate CPU validation before adoption. Recheck required-GPU drafts, masks, correction review, Apply and Undo. Performance and host diagnostic changes remain open.
