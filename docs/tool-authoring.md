# Make a typed tool

[Build a read-only project check and understand compatibility](capabilities.md) · [Saved editor profiles](host-profiles.md) · [Build a masked finish](finish-builder.md)

A tool packages one operation and its defaults. Choose a starter with `craft-ext tool new <kind> --id <owned-id>`. Run `craft-ext tool --help` to list keys. Studio’s **Tool designer…** uses the same [examples](../examples/tools/). The CLI replaces the example ID with yours. In Studio, change the package ID before saving.

| Starter keys | Editable defaults in Studio |
| --- | --- |
| `inspect` | Read-only issue checks for names, visibility, locks, item count and canvas size |
| `cutnotes` | Speech handles and a join comment prefix. Each marker change needs explicit approval. |
| `audio`, `quiet`, `markers` | Chain stages, minimum pause and speech handles, transient threshold and spacing |
| `matte`, `retouch`, `stroke` | Tonal range, detail and tone radii, brush size and pressure response |
| `guides`, `shake` | Grid density and gutters, shake frequencies, offsets and shutter angle |
| `delivery` | Output size, codec, signal and encoder policy. The editor controls the destination. |
| `curves`, `curvestack` | Per-channel control points on one adjustment or an ordered stack |
| `beats` | Minimum and maximum tempo, onset threshold and debounce |
| `place` | Fit a separately chosen PNG inside the canvas or place at native size |
| `fusion` | Three ordered exposures, translation search, manual offsets and deghost tolerance |
| `notes` | Choose export or import. [Sample sheet](../examples/notes/sequence.json) contains two comments at FilmCraft's tick rate. |
| `clonekeys`, `duplicate` | Nonzero frame offset or nested composition depth |
| `develop` | Channel combination and inversion followed by one to four ordered masked adjustments |
| `spectrum` | Hum, selected noise interval and frequency bands. [MainsCut](../examples/tools/MainsCut.json) uses 60 Hz without a noise print. |
| `lighting` | Key, fill, rim, material tint and gloss for a 3D subject |
| `reveal` | One or more visible starting points and a feathered [propagation interval](reveal.md) |
| `match` | Strength of RGB curves derived from an approved SDR reference and target. Both images stay in the host. |
| `flow` | Frame fraction, shutter and minimum motion |
| `filter` | Chroma key, edge refinement and spill. Open [RibbonSort](../examples/tools/RibbonSort.json) for pixel sorting. |
| `mix` | Linear two-layer blend mode and strength |
| `pattern` | Repetition, cutout, feather, detail and normal strength |
| `emitter`, `surface`, `rig`, `bodies` | Velocity and drag, amplitude and phase, bend and offsets, bounce and friction |
| `wipe`, `restore`, `picture` | Edge and direction, repair strength, color profile and byte limit |
| `captions`, `art`, `track` | Entry limit and offset, path fitting, search radius and stabilization |

Open [SilkHelix](../examples/tools/SilkHelix.json) to edit ribbon width and twist instead of the wave sheet provided by `surface`. **Advanced JSON** exposes the full declaration. **Use JSON** validates it and keeps the current operation.

A starter can be authored even if every editor currently refuses it. Check each target separately. Saving, inspecting and verifying never enable a tool.

## Edit a wipe

In a writable folder, substitute an ID you own.

```sh
craft-ext tool new wipe --id org.example.sweep
```

Open `org.example.sweep.json`. Keep the schema `craft.tool.1` and the `Wipe` command. Change the title and try setting `command.Wipe.softness` to `0.3` for a wider edge. Set `reverse` to `true` to mirror the sweep. The three integers in `version` identify the release of this tool. An editor reviews the packaged operation and controls access to the actual selection.

```sh
craft-ext tool pack org.example.sweep.json
craft-ext tool verify org.example.sweep.json org.example.sweep.craftplugin
craft-ext tool inspect org.example.sweep.craftplugin
craft-ext inspect org.example.sweep.craftplugin
```

Pack writes `<id>.craftplugin` in the current folder. Verify rebuilds the JSON and checks every package byte, so even a change to a single default requires repacking. Both inspectors show the requested access, operation and SHA-256 digest. Both list the current editor routes and refusal reasons. The package stays Off. Enabling it requires a separate review in the editor.

## Keep a revision

Keep the original pair together. Copy the JSON to `second.json`, increment the last number in `version` and edit the defaults. Use a fresh output path.

```sh
craft-ext tool pack second.json --output second.craftplugin
craft-ext tool verify second.json second.craftplugin
```

Rust callers can use `craft_ext::tool::save(folder, &tool)` to save both files under the tool ID. The exporter checks both paths before writing and refuses to replace different content. If export stops after writing the JSON, retry with the same tool to complete the pair.

## Make a finishing stack

In Studio choose **Soft Proof**, assign your own ID and edit the luminance window. Add an optional tone and texture layer, then up to four Curves layers. Each new layer gets a separately editable mask. The source mask is never a destination. To make a version for transparent artwork, choose Alpha and use only Curves. The same controls and host adapter handle both.

For text authoring, start from [SoftProof.json](../examples/tools/SoftProof.json). The input set is the selected raster and its selection. Keep `limit_to_selection` enabled. Set `retouch` to null to omit the correction. The ordered adjustment list runs from bottom to top. At least one output is required. The SDK derives the output slots from the validated steps. PhotoCraft stages all new layers before committing one native edit. Review both mask and color in an 8-bit sRGB document with an unmasked source layer.

## Editable looping sources

In Studio choose **Looping texture** in the tool designer. For text authoring choose `craft-ext tool new tile-motion --id <owned-id>`. This reuses the pattern controls and exposes horizontal and vertical travel in whole tile periods. Changing direction or duration never requires a new shader. The package requests one host edit. EffectCraft applies a native looping texture to one eligible solid. FilmCraft inserts a generated item in a bin and leaves the timeline alone.

Set a period of 8–512 pixels on each axis, a duration of 2–1,800 frames and travel between −8 and 8 periods per axis. Zero travel on both axes gives a still. Changing the seed or palette changes the tile. The relief control belongs to material maps and does not affect the color loop. The loop uses straight linear RGBA inputs, filters in premultiplied linear space and wraps across the tile boundary. Frame N wraps to frame 0 for a duration of N frames. Output through the byte adapter is straight sRGB, limited to 8,847,360 pixels. The shared prepared tile holds at most 4 MiB of pixel data. This excludes editor frame buffers and caches.

Check the `tool.tile_motion` capability in the intended host profile. Changing an authored file cannot change an already adopted native result. Review a new operation to apply different settings.
