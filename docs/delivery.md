# Contributor type 47 · Local movie delivery

This SDK profile proposes one progressive MP4 at the source frame rate. The
[example](../examples/delivery.json) selects frames 24 through 143. Replace
the range with `{"WorkArea":{}}` to use a marked work area. Both resolve to
a nonempty half-open interval of at most 108,000 source frames. Reject absent
marks, out-of-bounds trims and non-frame-aligned marks. Use native rational
frame-to-tick conversion with checked arithmetic. Never inherit In/Out.

The output name is a display label of 1–64 ASCII letters, digits, underscores
or hyphens, starting with a letter or digit. Never interpolate it into a path
or template. Even dimensions must be 64–4096 per side and at most 8,847,360
pixels. Check the actual native output dimensions after scaling and rounding.

## Adopt in craft-plugin-review at 0e70267

1. Copy the module and example to their matching locations. Declare
   `pub mod delivery;` in the crate root. Add `Delivery(crate::delivery::Delivery)`
   to `tool::Command`. Delegate validation to `d.validate()`, name it
   “Local movie proposal” and disclose “Review one movie request. Choose a
   destination and start export separately.” Add both editor targets and
   handle the variant in exhaustive matches. The example is the payload
   inside `command.Delivery` of a standard craft.tool.1 declaration. Keep
   the Tool reader's 16 KiB cap and identity checks.
2. Following explicit Enable, bind the review grant to the package, selected
   composition or sequence, revision, frame rate, range, signal and controls.
   Construct `delivery::Target` locally. Set hardware availability only after
   checking this exact profile, dimensions, rate and native encoder settings.
   Call `d.propose(&target)`. Show the resolved span, dimensions, signal,
   codec, encoder route, fallback policy and native audio settings. Disable
   sidecars and extra outputs. No launcher or automation dispatch.
3. Obtain separate approval for one new local MP4 through the native picker.
   Check the final resolved destination, including any template expansion.
   Require explicit user dispatch before adding any job. Recheck the grant,
   revision, destination, queue and capabilities at dispatch. Invalidate on
   any change or cancellation. Consume the ticket and grant immediately before
   one native submission. Enforce no overwrite at creation. Never start other
   ready jobs or append to a running queue implicitly.

## Native mapping

Use Rec.709 SDR H.264 High or HEVC Main. Rec.2100 PQ and HLG require the
matching native signal and hardware HEVC Main 10. Reject implicit tone
mapping, relabeling and codec changes. This deliberately limits the profile
to a subset of each editor's codecs.

- **EffectCraft** uses project-backed Render Queue items. Map the resolved
  range to `TimeSpan::Custom` and set one OutputModule with exact resize,
  RGB channels, format, profile and automatic level before setting the
  encoder. Verify the final encoder because format changes can reset it.
  Use BuiltIn for software or unavailable preferred hardware. VideoToolbox
  requires a successful native probe. A failed session requires a new review.
  See `crates/project/src/render_queue.rs` and `crates/export/src/encode.rs`.
- **FilmCraft** snapshots the sequence and settings on `export.queue.add`.
  Use a custom range and explicit MP4 settings. H.264 uses HardwareEncoding
  Off for BuiltIn and Auto for FilmAuto. Auto may fall back to software,
  so hardware-only H.264 is refused. FilmHevc requires a registered hardware
  encoder with no software fallback. Check `can_encode_hdr` for HDR and
  refuse if the selected factory cannot guarantee the requested hardware
  and precision. Queue start processes all ready jobs. Keep native start
  separate from add and review the queue scope before starting. See
  `crates/engine/src/export_tools.rs` and `crates/export/src/job.rs`.

After integration run the targeted delivery module tests. Exercise native
cancel, changed selection, occupied destination, unavailable hardware and
an unrelated ready job before enabling either editor route.
