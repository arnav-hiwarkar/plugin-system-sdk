# Make a Craft plugin

[Build a read-only project check and understand compatibility](capabilities.md) · [Saved editor profiles](host-profiles.md) · [Build a masked finish](finish-builder.md)

Choose a [showcase recipe](showcase.md) or run `craft-ext templates --showcase --for filmcraft`. The filter selects ten featured examples per editor. Omit `--showcase` to include other compatible recipes.

For a graphical authoring path see [Craft Plugin Studio](../studio/README.md). The CLI and desktop editor share `Draft`, the recipe validator and the same package writer.

Use the kit and editors from the same local handoff. These are development interfaces.
The source and package pairs in [examples/recipes](../examples/recipes/) are ready for the
editor workflow. The desktop builds are local development builds.

## Check compatibility before sharing

Choose one editor and a single package or suite. From the SDK root, try

```sh
craft-ext compatibility examples/cards/GuestCard.craftplugin --for photocraft
craft-ext compatibility examples/recipes/Aureole.craftplugin --for effectcraft --limit gpu.preview=0 --json
craft-ext compatibility examples/tools/Crosswind.craftplugin --for filmcraft
```

The check uses the SDK's current editor capabilities. It reads the package
without opening media, enabling plugins or granting access. Repeat
`--limit capability=version` for distinct capabilities to simulate a more
restricted editor. Zero disables a capability. A higher limit cannot add
support. For example, disabling `ui.card` refuses Guest Card, while disabling
optional `gpu.preview` lets Aureole use a fallback.

For each entry, check the editor menu, required selection and requested access.
A refusal affects only that entry. Read the reason before changing the package
or choosing another editor. A compatible result still requires review in the editor.

With `--json`, the `craft.compatibility.1` report includes the host, requested
limits, package identity and ordered entries. Each entry includes its descriptor
and contract, requirements summary, role, menu, selection and decision.
A missing editor target has a null role, menu and selection. Check each
`decision` for `compatible`, `fallback` with `notices`, or `refused` with a
`reason`. Exit zero means the report completed, even with refusals. Invalid
arguments and unreadable or invalid packages fail without a report.

## Ship several plugins in one suite

From the kit root, try two bundled recipes. Replace the example ID with one you own
and choose an unused output name. Quote a title that contains spaces.

```sh
craft-ext suite pack org.example.light "Two looks" looks.craftplugin \
  examples/recipes/Afterlight.craftplugin examples/recipes/Airwave.craftplugin \
  --version 2.4.1
craft-ext suite inspect looks.craftplugin
craft-ext suite inspect looks.craftplugin --json
```

Supply 2 to 16 validated single-entry native packages with distinct IDs. Suites
cannot contain other suites. The **entire declaration** must fit in 64 KiB,
including suite metadata. If it exceeds the limit, split the collection into
smaller suites. Keep the editable sources separately.

The suite version defaults to `1.0.0`. Changing it leaves the members' versions
and bytes intact. Packing refuses an existing destination, even for an identical
build. To revise a collection, pack again with a new output name.

Inspect the suite digest and each entry's ID, version, digest, requested access
and editor requirements before sharing. The JSON report (`craft.suite.inspect.1`)
includes the suite version as three integers and an `entries` array of descriptors.
Each entry starts Off. Packing and inspection grant no permissions.

## Browse packages without enabling them

In Studio choose **Package library…**, choose a local folder and search for a package.
Use the favorites filter to revisit a short list. **Inspect** checks the selected file
again and shows its requested access, digest, version and each recipient’s selection
requirements or reason for refusal. An exact match to a bundled recipe also shows
the example description. Changing a filename leaves that match intact.
Use **Back to draft** to return to your work. To apply a package, open it separately
in the recipient editor and review the actual selection there.

```sh
craft-ext library examples/recipes
craft-ext library examples/cards --json
```

Both views scan only the selected folder’s immediate `.craftplugin` files. No source
file is required. Nothing is installed, enabled or run. A complete scan succeeds
even when individual files fail. A folder error or a scan limit stops the command
without a partial report. Keep each folder within 1,024 entries and 256 packages.

The JSON schema `craft.library.1` contains `entries` and `rejected`. Each entry has
a file basename, a `descriptor` with Off status, operation, permission, detail and
recipient targets, an optional `example` and a `conflict` flag. Check each target’s
`refusal` before recommending an editor. Rejected files have a basename in `file`
and an explanation in `reason`. Different bytes with the same ID and version
block review of every conflicting copy. Move one revision out or give it a new
version and repack, then refresh. Identical copies can coexist.

Use the separate audit below when sharing editable recipes.

## Check a folder before sharing

Keep each editable recipe and its package together, for example `Aureole.json` and
`Aureole.craftplugin`. Run from the kit root with the CLI on your path.

```sh
craft-ext audit examples/recipes
craft-ext audit examples/recipes --json > inventory.json
```

For a folder meant for one editor, use `craft-ext audit my-pack --for photocraft`.
The command requires **every** pair to work with the named adapter. Choose
`effectcraft`, `filmcraft` or `photocraft`. Without a filter it requires at least one
compatible adapter per pair. A Grade can count toward several editors.

The command rebuilds each recipe in memory and compares the complete package bytes.
It checks the import offer while Off. It never enables a plugin, reads a project or
renders pixels. The `craft.audit.1` JSON lists the package SHA-256 in `sha256`, the
editable file SHA-256 in `source_sha256`, the recipe API, permission, menu and target
for each supported editor. A matching digest proves file identity only. Still review
the source and permission and try the package on a suitable project.

Save the report **outside** the checked directory. Only direct children with lowercase
`.json` and `.craftplugin` extensions belong to pairs. Split larger collections at
256 pairs or 1,024 entries. Resolve missing partners, symlinks, case-only name conflicts,
duplicate ID/version combinations and mismatched rebuilds before sharing. A failure
returns a nonzero exit code and writes diagnostics to stderr without a partial inventory.

## Choose an authoring path

For a first interactive tool try [SplitWash](../examples/live/SplitWash.live). Its two
point pairs share one Path group. PhotoCraft uses those controls to blend two separately
approved reference layers into the selection. [OrbitPath](../examples/live/OrbitPath.live)
uses a closed Shape group to animate a 3D formation in EffectCraft. [Flicker](../examples/live/Flicker.live)
uses neighboring brightness measurements within a shot in FilmCraft. For audio samples
use a [version 1 processing chain](audio.md) in the CLI or FilmCraft.

## Start with an algorithm or a file

[Write a formula](live.md) in Studio or a text editor. A loop expands to a finite graph at author time. [Place objects from an OBJ](mesh.md), [build a path](spatial.md) or [turn a palette into a Grade](portable.md). The optional --for flag checks the chosen editor before writing source and package together. Add --revision for a new pair named by digest. Keep input paths separate from outputs.

```sh
craft-ext live Ripples.live --id org.example.ripples --for photocraft
craft-ext mesh fan.obj --id org.example.fan --surface 28 --drop --for effectcraft
craft-ext portable Embers.gpl --id org.example.embers --for filmcraft
```

[Process a WAV](audio.md) to a new local file with a bounded DSP chain. This export stays separate from Dialogue's camera and Volume tools. The editors never load native libraries, custom shaders or executable guests from these files.

## Make your first editable package

Choose a template and an ID you own. These commands run in an empty working folder with the local binaries on your path.

```sh
craft-ext templates --for effectcraft --find glow
craft-ext create Aureole --id studio.example.first-light --for effectcraft
craft-ext verify studio.example.first-light.json studio.example.first-light.craftplugin --for effectcraft
craft-plugin-studio --open studio.example.first-light.json
```

Use **Save for editor…** to export a new matching pair with its digest in both filenames. In EffectCraft select a visible, unlocked layer, go to **Effect → Plugin Package…**, choose the package, then review and enable it for that layer. Preview, cancel or apply. Undo removes the edit. Keep the JSON for your next change. Only the package goes to an editor.

Try `create MicCheck --id studio.example.mics --for filmcraft` for a two-microphone cut or `create Trio --id studio.example.mix --for photocraft` for two named source layers. Each command prints the editor menu and target conditions.

`create` checks both destinations, writes source first and never replaces different files. If interrupted, run the same command to finish a missing file. After an edit use `pack <source.json> --revision --for <editor>` and pass the printed path to `verify`. Verification rebuilds from the actual JSON, compares every package byte, imports in the Off state and checks the named adapter. A match says nothing about publisher identity, target eligibility or render quality.

## Make a panel that follows the package

Run `craft-ext create Chromapath --id studio.example.path --for effectcraft`, then open the resulting JSON in Studio. Choose **Package controls → Control layout**. Name tabs and groups, choose a display and try changing the defaults. Preview in a separate window to try a narrower panel. **Save layout** records one Studio edit. Export again to change the editor package.

A recipe contains the values and a small optional layout map keyed by the exact scalar labels. This example assumes two sliders named Tint X and Tint Y with range 0 to 1, and an Exposure slider.

```json
{
  "Tint X": {"tab":"Color", "group":"Balance", "view":"pad"},
  "Tint Y": {"tab":"Color", "group":"Balance"},
  "Exposure": {"tab":"Light", "view":"dial", "nudge":0.1}
}
```

Put that object under `layout` at API `[1,36]`. The host draws it using its own egui context. Navigation, window lifetime, enabling and applying belong to the host. A package cannot open an OS window or execute an event handler. A control changes a typed value that the calculation must use. A button changes a toggle and segments choose a named option. Neither runs commands.

* Use `auto` for the native input alone. `dial` and `meter` show a continuous value. The meter shows the setting, not live audio. A `pad` starts at the X slider of a named X/Y pair. A `curve` starts at four consecutive unit sliders in X1, Y1, X2, Y2 order. The program chooses how to use those coordinates. The canvas keeps numeric input available. Use arrows to nudge and Space to change curve handles.
* Give neighboring controls the same group to collapse them together. Mark two neighbors `compact` for side-by-side editing where space permits. Find searches tabs, groups, headings, labels and hints. Reset visible uses the listed scalar defaults. Colors stay in the host picker.
* [Chromapath](../examples/recipes/Chromapath.json) shows all six displays. [ColorDeck](../examples/recipes/ColorDeck.json) uses 97 blocks and 25 parameters for eight tone bands. Visual host adapters v16 accept at most 32 controls including eight colors, 128 blocks in field v13, and the same 128 × 1024² work limit per picture. A larger field can require a smaller selection. FilmCraft Dialogue has its own form and retains its earlier limits. Verify the intended destination before sharing.

For offline authoring, start with [custom math](numeric-bake.md), [3D paths](spatial.md) or [palette import](portable.md). None grants access to editor documents.

## Work with audio and time

Open [DipGuard](../examples/workflows/DipGuard.json) with `--panel`. **Detection** picks a direction and **Response** sets the correction weight. It compares a frame's mean RGB with the median of that frame and its immediate neighbors in the shot. Only the part of the change in the chosen direction contributes. Set **Threshold** just above the ordinary frame-to-frame variation. Select a 3–360 frame Rec. 709 clip in FilmCraft, approve neighboring measurements and inspect the shot edges. A shot boundary duplicates the current reading on the missing side. This effect does not process arbitrary decoded frames.

[HostBed](../examples/workflows/HostBed.json) pairs two microphones with an optional music envelope. Select a two-camera clip and a background clip with static Volume. Review each microphone separately. **Music follows** chooses both speakers or the starting microphone only. **Hold on overlap** controls camera voting. Both options share **Speech floor**. Approve Volume separately to review or change music keys. Volume and camera edits require separate applications. The Studio example uses generated inputs.

Both examples come with a matching package in the same directory. Use `craft-ext verify examples/workflows/DipGuard.json examples/workflows/DipGuard.craftplugin --for filmcraft` and repeat for HostBed.

## Build a spatial effect, a panel or a motion rig

This walkthrough covers recipe API 1.36. EffectLayerV16, FilmClipV16 and PhotoSelectionV16 accept the shared tabbed panels and field v13. FilmDialogueV9 supports conditional panels, native radio groups, units, named values and steps. Each host still checks the actual selection, media, requested operations and working space. A template destination means the adapter understands the recipe.

Start in a clean folder with an ID you own.

```sh
craft-ext templates --find "custom convolution"
craft-ext from Chisel --id studio.example.carve
craft-ext pack studio.example.carve.json --for effectcraft
craft-ext inspect studio.example.carve.craftplugin
```

Open the JSON in Studio to edit the matrix or reorder its bloom pass. Save the source and export a new revision. A spatial Grade has no cube representation. Removing its final optical pass changes the meaning of Source back to RGB. Keep an editable copy before changing modes.

### Light and color

Use [Afterlight](../examples/recipes/Afterlight.json) for threshold bloom, [Scanline](../examples/recipes/Scanline.json) for CRT, [Etch](../examples/recipes/Etch.json) for a Sobel outline and [Highbeam](../examples/recipes/Highbeam.json) for bright HDR input. [Nightwire](../examples/recipes/Nightwire.json) combines edges, bloom and a switchable CRT finish. These are independent recipes. Do not assume a visual match to other plugins.

* API 1.27 adds `optics` to Grade. Version 1 takes one to four ordered Bloom, Outline or Crt passes. A program receives each pass's fractional index as Source. A single pass gets zero. Its RGB output multiplies gain, threshold and radius or softness respectively. For CRT the three multipliers are scan depth, grille and separation. Recheck the mappings when reordering. Omit the program for literal values.
* Start with [LinePair](../examples/recipes/LinePair.json) for alternate scanlines or [LumaVeil](../examples/recipes/LumaVeil.json) for a neutral highlight threshold. [Airwave](../examples/recipes/Airwave.json) adds sharpening and bloom before the screen pattern. [SoftPrism](../examples/recipes/SoftPrism.json) layers four halo sizes. [ColdPress](../examples/recipes/ColdPress.json) and [LightMap](../examples/recipes/LightMap.json) combine signed filters or edge detection with colored halos.
* API 1.29 adds optics version 2. A Kernel takes nine row-major signed weights from top left to bottom right, with absolute sum at most 16, amount 0–1, gain 0–2 and bias −2 to 2. Program output multiplies amount, gain and bias. [Clarity](../examples/recipes/Clarity.json) and [Chisel](../examples/recipes/Chisel.json) show sharpening and directional relief. The CPU keeps only three input rows for this pass. Edges repeat. Where a neighbor has less coverage, the center color fills the missing coverage. Alpha stays unchanged.
* Pixels are premultiplied in the host's linear working primaries. Grade contrast and saturation run before the passes. Strength mixes with the original. The common limit is 9,437,184 pixels and 16,384 per side. Reduced preview sampling can change the apparent detail. The optional GPU path uses fixed host shaders, up to 2,097,152 pixels and 134,217,728 taps. Studio and PhotoCraft compare optical proposals against CPU output. Device refusal, mismatch or excess work leaves the CPU path available. EffectCraft (plugin-gpu) and FilmCraft (gpu-grade-sample) offer opt-in optical comparison during private video preview. They compare every linear component before Strength, share source-pixel CRT row and column coverage at reduced scales, and keep the CPU result on any difference. This adds comparison work and leaves playback and export on CPU.
* EffectCraft requires a visible non-adjustment layer in a supported built-in working space. FilmCraft requires an online local movie or still and Rec.709 or Rec.2020 primaries. PhotoCraft supports untagged sRGB and Display P3 under the corresponding built-in working spaces, supported tagged RGB16, and embedded linear-sRGB float for optics. Higher depths use CPU only with 2,097,152 pixels and 128 tiles maximum. See the editor guides for profile restrictions.

### Build a stack from two looks

Set the pass order first. In Studio, open Aureole and expand **Generate pass controls**. Choose **Append passes and generate controls…** and open Porthole.json or Porthole.craftplugin. The two programs are evaluated separately at their original pass positions. The result gives you independent controls for light and lens distortion. **Replace program with pass controls** converts just the open stack. **Undo edit** restores the old program.

From a fresh output directory with the kit's recipe directory in `$looks`, try these commands.

```sh
craft-ext stack "$looks/Aureole.json" --then "$looks/Porthole.craftplugin" --id studio.example.bevel
craft-ext stack studio.example.bevel.json --then "$looks/SilverDust.json" --id studio.example.grit
craft-ext pack studio.example.grit.json --for effectcraft
craft-ext verify studio.example.grit.json studio.example.grit.craftplugin --for photocraft
craft-ext panel "$looks/Glasshouse.json" --id studio.example.cinema
```

Rust authors can call `Draft::with_optical_panel()` or `base.append_optics(&other)`. Both return a new editable draft. The first grade's contrast and saturation run once, with its strength controlling the whole stack. The appended grade must have all three global controls at one. Use at most four passes and twelve distinct variation names. A shared variation name changes both parts. A name on only one side leaves the other at its defaults.

These actions replace the old program and layout. They check the effective pass values for every named look and the defaults. Each pass gets three sliders in its own section, including integer pixel controls where applicable. Kernel offset keeps its original sign. The displayed pass settings now act as ceilings for the generated program. Use **Package controls** to change the resulting values. Reordering passes later can change which channels a program drives because the program reads pass position.

### Gradient outlines

Choose **+ Contour** in Studio, or start with [TraceLight](../examples/recipes/TraceLight.json). Pick three colors and the gradient direction. Lower **Keep original** to zero for lines over black. Set threshold and softness to suppress texture. The generated panel exposes gain, threshold and softness to the editor. The palette, direction, signal and background mix are author settings in Studio.

[Cutline](../examples/recipes/Cutline.json) follows alpha edges and adds a halo. Use a cutout. A fully opaque clip has no internal alpha edges. [NeonWeave](../examples/recipes/NeonWeave.json) smooths the image with a 3 × 3 kernel, isolates luminance edges and adds near and far diffusion. Keep the original alpha in every case. Light stays within that footprint. Neither mode recognizes objects or segments a subject.

Recipe API 1.35 adds optics v6 for the v15 layer, clip and selection adapters. Each pass uses a clamped 3 × 3 Sobel neighborhood of premultiplied linear luminance or alpha. The CPU holds three scalar rows and at most one RGB palette row. The host shader uses the same thresholds, palette and alpha rule. The comparison keeps CPU results on any float difference. Choose a plain Outline in an earlier stack for a single color.

### Curved glass and grain

API 1.34 adds optical stack v5 for the v14 layer, clip and selection pickers. Use **+ Lens** or **+ Grain** in Studio. [Porthole](../examples/recipes/Porthole.json) and [SilverDust](../examples/recipes/SilverDust.json) isolate each pass. [Glasshouse](../examples/recipes/Glasshouse.json) runs highlight diffusion, 360 scan lines, a bowed screen and grain with independent controls. [Darkroom](../examples/recipes/Darkroom.json) combines sharpening, amber halation and paper grain. Select **Preview through** to inspect an intermediate result. Choose **Full stack** to export.

* Lens samples the same approved plane outward from its center. Bend, fringe and shade range from 0 to 1. At the corners the maximum radial expansion is 50% plus up to 3.125% for green and 6.25% for blue. Shade reduces corner brightness. Outside pixels contribute black. Bilinear reads use fixed-point locations on both CPU and GPU. The alpha footprint stays at its original coordinates. The CPU processes the two halves from the center out. The serial path needs one temporary row. With parallel-optics it can stage up to 65,536 pixels (1 MiB) at a time. Grain uses independent rows without a staging band. Both check cancellation on the calling thread between batches.
* Grain adds a deterministic signed linear offset weighted by opacity. Amplitude is 0 to 0.5, color variation 0 to 1, cell size 1 to 32 pixels and the seed an unsigned 32-bit integer. The pattern is fixed in the approved image. A reduced preview attenuates subpixel grains and rounds cell widths to whole pixels. This is static texture. Animated noise and changing glitch patterns require a time input.
* The field's RGB scales bend, fringe and shade for Lens, or amplitude, color and cell width for Grain. The seed stays fixed. The existing four-pass, input-size and GPU budgets still apply. The GPU charges 12 taps per lens pixel and four for grain. Exact editor comparison falls back to CPU on a difference.

### Resolution-aware screens and soft glow

API 1.32 adds **+ Diffusion** in optical stacks v4. It requires adapter v12 for a layer, clip or selection. Try [Aureole](../examples/recipes/Aureole.json) for a perceptual halo, or [Firelight](../examples/recipes/Firelight.json) for two linear passes with separate falloffs. Both templates give the artist Glow, Threshold and Spread controls. Review them on the current target before enabling.

`Diffusion` distributes brightness above a threshold using a two-sided exponential on each axis. At the chosen radius the kernel has about 7% of its central weight and it extends beyond that radius. Light leaves the frame at the boundary. Turn on `perceptual` to measure and add highlights on an sRGB-shaped curve in the working primaries. The host still supplies and receives associated linear color. The pass preserves alpha. Its radius, threshold, knee, gain, tint and field bindings use the Bloom ranges.

The CPU uses 48-row bands and one saved row per band boundary, fewer than 12 MiB of RGB scratch at the admitted sizes. Hosts can enable the `parallel-optics` feature on craft-field or craft-plugin-lab to use their Rayon pool on images of at least 262,144 pixels and 256 columns. Only independent rows and final pixel transfers run concurrently. The host thread checks cancellation between batches of at most 65,536 pixels and at every vertical recurrence row. Scalar hosts keep row checks. The GPU scans one private row or column per invocation and requires both dimensions at most 4096 within the usual 2,097,152-pixel ceiling. A device-local 64 KiB plus eight-byte response table holds only transfer coefficients. Numeric disagreements in editor comparison modes retain the CPU result.

API 1.30 adds optics version 3 to the v10 layer, clip and selection adapters. Prior adapters refuse it before Enable. The limit stays at four passes. In Studio choose **+ Line screen** or **+ Soft glow**. Start with [Telecast](../examples/recipes/Telecast.json), [Monitor](../examples/recipes/Monitor.json), [Radiance](../examples/recipes/Radiance.json) or [Twilight](../examples/recipes/Twilight.json).

* A `Raster` sets 1–2160 lines across the current input height. In PhotoCraft this is the selected crop. A 360-line screen has a three-pixel period at 1080 and six at 2160. The phase shifts the pattern in cycles. The three field outputs multiply depth, phase and linear gain respectively. Depth and phase range from zero to one, and gain from zero to two. The pattern fades to its average between three and two samples per cycle. To see the bands in a small preview, reduce the line count. Use Crt for fixed source-pixel spacing.
* A `SoftGlow` spreads the whole color of pixels above a linear-light threshold using triangular weights. The soft knee fades in from threshold minus knee to threshold plus knee. At zero knee the threshold is inclusive. Bloom spreads only the excess. Both use gain, threshold and radius multipliers. Radiance starts at a linear threshold near 0.214, which corresponds to 50% sRGB gray. The radius ranges from 1 to 96 source pixels. The CPU keeps at most 194 rows of RGB history, one light row and running sums across the width. Both passes preserve alpha and use the same optional comparison path and CPU fallback as earlier optics.

### Panel layout

Open [Rasterglass](../examples/recipes/Rasterglass.json) and expand **Control layout**. Select a scalar, name up to six distinct in-range values, choose a positive increment and enter a short unit. These buttons write the same register as the editable number. Integer sliders need integer stops and increments. A choice can show all its options inline. For Rust authors these map to `ControlStyle`, `PanelStop` and `Draft::with_style`. The following is a layout entry for a 0–100 slider.

```json
"Scanlines": {
  "section": "Screen",
  "unit": "%",
  "stops": [{"label": "Clear", "value": 0}, {"label": "Arcade", "value": 65}],
  "nudge": 1
}
```

API 1.28 supports `"when":{"control":"CRT finish","equals":1}` on later controls, including nested conditions. Hidden values are retained. Use the same switch in the math when an entire pass should be bypassed. UI metadata never grants read or write access.

### Animation and simulation

* [Ricochet](../examples/recipes/Ricochet.json) and [PlumbLine](../examples/recipes/PlumbLine.json) add physics to existing 2D layers. Open one in Studio and scrub **Motion sample**. The five example pivots show what gravity, springs, drag and bounce do. Switch on **Simulate contacts** in a whole-layer Motion to make your own. Turn off **Text layers only** first. Use `craft-ext pack examples/recipes/Ricochet.json` on a fresh source copy and review it in EffectCraft.
* [Cascade](../examples/recipes/Cascade.json) is text-only Motion. [Parade](../examples/recipes/Parade.json) and [Curtain](../examples/recipes/Curtain.json) animate selected layers. Source carries local progress, fractional layer index and global progress. XY outputs approach the resting position, Z scales opacity if fade is on. Select up to twelve eligible 2D layers in order or one text layer with up to twelve words or non-space characters. The first selected layer sets the time span. Choose the unit before enabling. Reducing key density keeps the endpoints but can change the interpolated path.
* [Drop](../examples/recipes/Drop.json), [Lanyard](../examples/recipes/Lanyard.json) and [Chime](../examples/recipes/Chime.json) start from a static Formation. Turn on **Simulate contacts** to edit gravity, velocity, floor, bounce, drag and adjacent springs. Up to 48 equal-mass sphere proxies take 256 fixed steps. A pinned first body must clear the floor. The resulting 33 poses scale to the anchor span, subject to native key and geometry budgets. The solver does not read scene meshes.
* For FilmCraft optical automation, place Strength keys on up to 64 different clip times and preview before applying. The native project preserves the passes and keys. Interchange omits them.

### Draw or import samples

Open **Sample curve** on a non-optical recipe. Drag a channel or select a point and use its numeric sliders. **Reverse** flips the order. Changing the point count interpolates all channels and can soften a narrow peak. **Keep program** adopts the edited program. **Cancel** restores the prior program. Reopen a generated path from its JSON or a package fork. Recognition checks the complete wiring, including slider ranges. If the wiring changed, Studio offers a replacement and warns before keeping it.

Save points for reuse with **Templates… → From sample curve…**. Choose the new operation first. A `craft.samples.1` document holds 2–17 equally spaced triples from 0 to 1, within 4096 bytes. **Curve shift** adds an offset before lookup. Values outside the path hold the nearest endpoint. **Curve amount** blends toward the sampled result. These controls stay in the recipe when you save the points separately. A cube used as a path contributes only the 17 neutral samples from its normalized grid.

| Operation | Horizontal axis | Three outputs |
|---|---|---|
| Motion | Local layer or text progress | X progress, Y progress, opacity when fade is enabled |
| Beacon | Layer time | Light X, light Y, brightness multiplier |
| Formation | Ordered object fraction | X, Y, depth |
| Drift | Layer time | Simulation time, size and intensity fractions |
| Dialogue | Fraction of microphone overlap | First and second vote weights, gate |
| Pulse | Fraction of clip trim | Lift and reduction weights, gate |
| Grade, Portrait, Mend | Weighted input RGB | Output RGB |

A gate below 0.5 suppresses the vote or correction. The destination retains its native admission rules. On Motion, set nonzero travel for both axes to use both position tracks. See [Sail](../examples/recipes/Sail.json), [Tape](../examples/recipes/Tape.json) and [Inkstone](../examples/recipes/Inkstone.json) and their [sample files](../examples/samples/). Use [MicCheck](../examples/recipes/MicCheck.json) in Dialogue to try conditional microphone voting with named percentage and RMS values. A control cannot enable an input.

From the kit root with a fresh output name, try the following.

```sh
craft-ext from-samples examples/samples/Sail.json motion --id studio.example.entry
craft-ext pack studio.example.entry.json --for effectcraft
```

The Rust author API exposes `SampledCurve::new`, `read`, `from_cube`, `resampled`, `draft`, `blocks` and `from_blocks`. For an offline C++17 starting point, use `craft-ext cpp Sail --id studio.example.flight` and follow the C++ workflow below.

### Custom computation outside editors

In Studio choose **Bake numeric source…** and inspect one [numeric program](../experiments/tile/examples/bake/). Choose a 17³ synthetic color grid for Grade or a 17-point path for any operation. The dialog shows the immutable source and number of assignments. **Allow this computation once** starts a fresh child. Cancel during work or go back afterward to keep the current draft. **Open editable draft** brings a completed result into normal Studio preview and package export. Editing a source on disk requires choosing it again.

```sh
craft-ext bake experiments/tile/examples/bake/Arc.rgb --allow-generated-curve beacon --id studio.example.arc
craft-ext pack studio.example.arc.json --for effectcraft
craft-ext bake experiments/tile/examples/bake/Tide.rgb --allow-generated-grid --id studio.example.tide
craft-ext pack studio.example.tide.json
```

The CLI and Studio interpret [craft.rgb.1](../experiments/tile/README.md#bake-a-custom-color-algorithm-offline) in a separate process. The fixed language has 16 scalar registers, up to 8 KiB of source and at most 96 assignments per sample including repetition. Nonfinite intermediates and outputs outside 0–1 are refused. At most 471,648 assignments run per grid. The parent checks the complete reply and enforces a five-second deadline. Interactive CLI users can press Enter to cancel. Missing Linux bubblewrap or macOS sandbox-exec support, failure to start, cancellation or an invalid result ends the request without a new recipe. Review the error and retry with a fresh grant.

This is an experimental offline path. It requests no project, file or network operations inside the numeric language. Only the table or ordinary field blocks go into a recipe. Runtime OS confinement and termination remain unverified. The separate Wasmtime example shares the grammar and transfer limits, generates a module from the typed instructions and still needs compiler memory qualification on macOS. Neither the CLI nor Studio loads an arbitrary executable or guest. Imported packages always start Off in the editor.

## Build an editable plugin in Rust

Use the `craft-plugin` crate with its `recipes` feature. The [Halo example](../crates/craft-plugin/examples/halo.rs) draws a soft colored ring around a draggable center in PhotoCraft. Its `ring` function takes and returns a wire so a larger calculation can reuse it. Running an author tool is only needed to produce data. Editors read the package without loading that tool.

```rust
use craft_plugin::author::{Draft, Op, Settings};

fn tint() -> Result<Draft, String> {
    let settings = Settings::Portrait { radius: 2, detail_gain: 1.0, tone_gain: 1.0 };
    Draft::build_program("studio.example.tint", [1, 0, 0], settings, |p| {
        let image = p.apply(Op::Original, [])?;
        let tint = p.color("Tint", [1.0, 0.8, 0.6])?;
        let weight = p.slider("Strength", 0.4, 0.0..=1.0)?;
        let warm = p.apply(Op::Mul, [image, tint])?;
        p.apply(Op::Mix, [image, warm, weight])
    })
}
```

Use `draft.source()?` to get editable JSON or `draft.recipe()?.pack()?` for a single package. A wire can only connect to earlier expressions from the same build. Each operation checks its input count. `p.point("Center", [0.5, 0.5])?` makes two linked sliders and an XY vector. `p.control` accepts a ControlKind for whole numbers, toggles and choices. Returning a wire keeps only the branch that produces it. All editor, permission and work limits still apply.

The example can write either format to standard output. Use an empty directory for the outputs. Open the source in Studio to customize its identity and edit the blocks, or import the package through PhotoCraft’s plugin chooser.

```sh
cargo run --locked -p craft-plugin --features recipes --example halo -- --source > Halo.json
cargo run --locked -p craft-plugin --features recipes --example halo -- --package > Halo.craftplugin
```

## Generate an editable plugin in C++17

Use `craft-ext cpp Trio --id studio.example.two-lights` in an empty directory. The command writes a self-contained author program named `studio.example.two-lights.cpp`. Start with Crown for geometry or Marigold for Grade. Choose a template with a program. A settings-only preset has no calculation to translate.

The generated source includes a local `Program`, wire values, the template settings and the current palette of `op_*` methods. Edit the calls in `main`. For example, use `const auto w = p.slider("Mix", 0.6f, 0.0f, 1.0f);` followed by `const auto result = p.op_mix(a, b, w);` where a and b are earlier wires. Emit the last wire with `p.emit(std::cout, result);`. Preserve labels used in variations and layout metadata. Loops in your author code may build a finite graph. They do not execute in the editor.

Choose `craft-ext cpp Chromapath --id studio.example.my-panel` to start from a panel. Each `p.panel` line binds an existing scalar label to a display, optional tab, optional group and compact flag. For example, `p.panel("Exposure", Program::View::Dial, "Finish", "Output", false);` puts the Exposure dial on Finish. A later call for the same label replaces those four presentation choices. It preserves the original hints, stops and conditional rules in `Program::details`. The supported views are Auto, Dial, Meter, Pad, Curve, Button and Segments. The packer checks compatibility, including companion sliders for pads and curves.

In Rust, [Halo](../crates/craft-plugin/examples/halo.rs) uses `Program::point` with `ControlView::Pad` on the X label. `Draft::with_style` checks each binding before returning the next draft. Add a current kit dependency with the `recipes` feature for this API.

A local C++17 compiler can turn that file into an author tool. Redirect its standard output to `studio.example.two-lights.json`. Run `craft-ext pack studio.example.two-lights.json --for photocraft`. Only the validated package goes to the editor. The CLI does not invoke a compiler or run an author binary. No native library, source code or executable is accepted by the editor.

## Fit a local color key

Start with **Learn colors…** in Studio or use the [Marigold swatches](../examples/learning/Marigold.json). Choose colors to include and exclude in the same RGB encoding as the intended input. Use the probe to see which group is closer. The signed margin is distance to the nearest excluded center minus distance to the nearest included center. A positive number favors inclusion. It is a distance difference, without probability calibration.

```text
craft-ext learn examples/learning/Marigold.json grade --id studio.example.petals
craft-ext pack studio.example.petals.json --revision
```

Choose `portrait` for per-pixel selection work. Grade evaluates the fitted model on the 17³ table at bake time, so small color boundaries can soften. The [Marigold recipe](../examples/recipes/Marigold.json) is a hand-rounded example with four centers per class. Try **Show mask** to inspect the key, then turn it off to recolor with **Tint**. Save your training swatches separately. A package contains editable center colors and may reveal the exact swatches for singleton clusters.

Rust authors can call `Swatches::read(bytes)?.fit(|| still_current())?` and `model.draft(id, operation)?`. Use `model.decision(program, rgb)?` as a wire in a different computation. A swatch file is limited to 16 KiB and 1–128 RGB8 values per class. The two classes cannot share a sample. The author fits up to four centers per class using farthest-first seeds and up to eight k-means updates. Training checks cancellation between updates. Inference uses at most eight RGB distances, six minima and one subtraction, inside the normal field budget. This model classifies colors only. No external models, model runtime, downloads or additional permissions are involved.

## API 1.26 contracts

Use EffectLayerV6, FilmClipV6, FilmDialogueV6 or PhotoSelectionV6. A field with more than 32 assignments uses v12, up to 64 assignments. The work ceiling remains 134,217,728 units, including unused blocks. API 1.25 permits 16 total controls with at most eight color pickers. Older versions keep their own limits. Field v12 uses the same input-family restrictions as v11.

- **Control layout** stores a map keyed by scalar label. An entry like `"Softness":{"section":"Edges","hint":"Soften the key.","logarithmic":true}` begins a section before that control. Headings allow 32 characters and hints allow 120. Logarithmic editing requires a continuous slider with a positive minimum. The stored value stays in its original units. Dialogue shows headings and hints on the native form and keeps its ordinary numeric fields. The shared slider widget honors all three properties.
- **Trio** uses `reference` and `second` for the two independently chosen donors. Each donor is composited over the target using its own alpha. Use `refalpha` and `secondalpha` for opacity. A second donor requires a first. Both must match the selection extent. Two donors limit the target to 2,097,152 pixels and the donors together to 16 MiB. Work limits can reduce this further. Run `craft-ext fit Trio.craftplugin 1600 900` to check a crop without reading the images. Apply only changes target color.
- **Crown** places 96 static solids. Animated positions or ungrouped camera follow allow up to 48 solids. EffectCraft budgets 49,152 facets and 9,570 keys across the rig, geometry and optional links. A moving linked formation can reach the key budget earlier. Groups can carry camera motion on one null. A baked path uses the first and last visible composition frames.
- **Squall** drives 4,096 particles for four seconds. Count times seconds may reach 16,384. Count times squared radius may reach 1,179,648. Excess time or size on an existing keyed effect can lower the drawn count. Effect Controls reports thinning at the playhead.
- **GPU preview** is opt-in. Studio and PhotoCraft support admitted neutral-gain Portrait programs, including both donors, and a baked Grade table. Studio checks the full RGB8 proposal against CPU before showing an accelerated result. PhotoCraft always checks GPU proposals against CPU up to 2,097,152 pixels, keeps CPU on any byte difference and uses CPU alone above that size. FilmCraft offers a 256 × 64 SDR Grade chart, independent of the floating-point video renderer. The host generates the shaders. Packages contain no shader source. CPU fallback remains available. No runtime accuracy or performance claim has been established.

### Preview reuse and lifetimes

A native job links its stop flag with `Cancellation::for_request` before starting a decoder. Replacing the request stops just that job. Revoking the grant or replacing the import stops associated requests. Check the grant before accepting any pixels. Keep `PixelWorkspace` with an immutable approved selection, never across imports. The GPU worker retains up to four pipelines and limits reusable source storage to 48 MiB. Submitted scratch must finish before reuse. A pipeline by itself contains no user pixels.

For microphone controls, keep the analyzed votes only for the same grant, input revisions, package controls and authorized outputs. Replay detector settings against those votes. A change to the package signals needs fresh analysis. Camera-only review does not evaluate Volume-only branches. For masks, keep the full input extent for UV and neighborhood math even when skipping untouched rows and blocks.

## Choose a template

In Studio, choose **Templates…** and a host operation. In a terminal, use `craft-ext templates` to see the same sources. For example, `craft-ext from Copper --id studio.example.copperlook` writes an editable selective grade. The SDK equivalent is `Template::named("Copper")?.create("studio.example.copperlook")?`. Templates are compiled into author tools only. The editor receives the same one-member package as for a recipe you wrote yourself.

For a live sample, open **Templates… → Browse and preview…** and choose an editor. Search terms match template names, descriptions, controls, named variations, expressions and supported capabilities. Every word must match. The editor filter checks the declared adapter profile, so compatible Grade recipes appear for all three editors. Actual layer and clip checks happen at import. Try these searches after building the CLI.

```sh
craft-ext templates --for effectcraft --find "animated motion"
craft-ext templates --for filmcraft --find "frame measurements"
craft-ext templates --for photocraft --find "offset"
```

In Rust, `Template::search("animated motion", Some("EffectCraft"))` returns matching entries. Each includes the permission, destinations, controls and field cost. `Template::index()` also reports any recipe that failed to pack or review. This index is local to the author tool and contains no user files.

## Make a plugin with its own controls

After the CLI build, try a starter in an empty directory.

```text
craft-ext new portrait --id studio.example.print --controls
craft-ext pack studio.example.print.json --revision --for photocraft
```

Choose the printed file in PhotoCraft. Try Shadow lift and Split tone, then Preview.
Change the paper color in the JSON and pack again. The digest suffix changes with
the bytes, so both versions stay available. Reimport and enable the new one.
Use `craft-ext guide` to read this page from the terminal.

| Starter | Example | Author controls |
|---|---|---|
| `formation` | [Helix](../examples/recipes/Helix.json) | Turns controls the 3D path through 18 native spheres |
| `pulse` | [Lantern](../examples/recipes/Lantern.json) | Shadow protection and a separate brightening weight for exposure correction |
| `drift` | [Fireflies](../examples/recipes/Fireflies.json) | Pulse frequency and depth over a deterministic particle flow |
| `grade` | [Harbor](../examples/recipes/Harbor.json) | Cool shadows and warm highlights in a shared RGB transform |
| `mend` | [Dust](../examples/recipes/Dust.json) | Donor lift, dust-speck and hairline brushes |
| `portrait` | [Prism](../examples/recipes/Prism.json) | Shadow lift and split tone mix ink and paper colors |
| `beacon` | [Pendulum](../examples/recipes/Pendulum.json) | Swings and swing size drive the animated path |
| `dialogue` | [Crosstalk](../examples/recipes/Crosstalk.json) | Minimum RMS gap and starting microphone weight affect cut suggestions. Adjust before Enable |

### Check the destination before export

Studio's **Review · Off** section, `craft-ext pack` and `craft-ext inspect` list each applicable editor with its picker and selection requirements. For example, a Grade lists three editors. A Dialogue program with RGB pickers shows a warning because the microphone form supports numeric controls only. Replace each picker with a fixed vector or a group of sliders. For a Beacon pack that needs pressure, choose **Bake all presets** in Studio and review the stroke again.

To require a specific editor, add `--for effectcraft`, `--for filmcraft` or `--for photocraft` after any `--revision` flag. The CLI stops before writing if that editor cannot accept the operation or its required capabilities. The flag leaves package bytes and portability unchanged. Untargeted export permits sharing a package as a source of reusable parts.

In a Rust author tool, `craft_ext::pair::check(source, package, editor)?` verifies a pair in memory. `craft_ext::pair::save(folder, source, package, editor, true)?` writes both digest-named files. In the SDK, `recipe.destinations()?` returns each candidate's `editor`, `menu`, `selection` and `compatible` result. Editors select the same versioned profile through `Review::offer_for`. They still check the current target, project and media locally. Compatibility grants no access. Enable is a separate user action for each import.

### Share a gradient across editors

Start with **Templates… → Grade → Sunrise → Edit gradient**. Select Horizon using **Stop 2** and drag the handle to choose the brightness where the middle color appears. Click the swatch to edit it. Double-click the strip to insert a fixed color sampled at that point. **Add stop** inserts one in the largest gap. Dragging keeps each interior stop between its neighbors. Choose **Editor color picker** and give the stop a unique label to make it adjustable in an editor.

**Save colors…** writes a separate gradient file. **Load colors…** reads that file or recovers the colors from a gradient recipe or package. It keeps the current coordinate and target. **Keep program** records one undoable edit. **Continue in blocks** shows the underlying expressions. A manually rewired or compacted graph can still run even if the gradient editor can no longer recognize it. Keep the gradient file for future reuse.

| Example | What drives the strip | Result |
|---|---|---|
| [Sunrise](../examples/recipes/Sunrise.json) | RGB brightness | A smooth three-color Grade in all three editors |
| [Lustre](../examples/recipes/Lustre.json) | Layer time | A Beacon changing from ice to ember with linear interpolation and an adjustable radius multiplier |
| [Batik](../examples/recipes/Batik.json) | Magnitude of signed local detail | Four distinct ink bands on a PhotoCraft selection |
| [Festival](../examples/recipes/Festival.json) | Instance order | Four bands of sphere colors on an editable 3D arch |

In an empty folder after the CLI build, use the following commands. The first package supplies the three colors for a second program.

```text
craft-ext new grade --id studio.example.dawn --gradient
craft-ext pack studio.example.dawn.json
craft-ext gradient studio.example.dawn.craftplugin
craft-ext new portrait --id studio.example.paper
craft-ext gradient studio.example.paper.json --apply studio.example.dawn.gradient.json radius --id studio.example.sunspot
craft-ext pack studio.example.sunspot.json --for photocraft
```

Use `auto` for brightness on Grade, Portrait and Mend, layer time on Beacon or instance order on Formation. Portrait also supports `across`, `down`, `radius` and `detail`. Spatial ramps use the shorter side of the selection as their width or diameter. Beyond either end the terminal colors hold. Detail uses the length of the difference between original RGB and its selected local mean.

For RGB targets the gradient replaces the program. Keep a copy and use **Run after** to chain two RGB programs. For Beacon and Formation choose an existing path. The gradient replaces just the tint branch and keeps shape, motion and controls used by those branches. Tint multiplies the native colors. Use white in the native color settings for the strip colors. The standalone gradient file carries no path, target selection, grant or media.

Use [Sunrise.gradient.json](../examples/gradients/Sunrise.gradient.json) as a file template. The schema is `craft.gradient.1`. Use two to six stops in ascending order from 0 to 1, spaced at least 0.001 apart. RGB channels run from 0 to 1. A missing label fixes the color in the program. Keep the file within 4 KiB, the complete field within 128 blocks and the whole program within 32 total controls. The gradient editor exposes up to four stop colors. Smooth uses fewer blocks than linear or nearest. Nearest changes color at the midpoint between stops. Grade still passes through the native interpolated 17³ table, which can soften sharp changes.

In Rust use `Gradient::read(bytes)?` or `Gradient::new(Interpolation::Smooth, stops)?`. Call `gradient.apply(&draft, GradientInput::Automatic)?` and pack the new draft. Use `draft.gradient()?` to recover a strip and its input, or `Gradient::extract(bytes)?` for an editable source or a canonical package. `gradient.source()?` returns standalone file bytes.

### Reuse another program

In Studio open **Edit blocks → Reuse program…**. Choose a compatible template or open a source or package. The incoming program contributes its math, sliders and color pickers. The base supplies the operation, native defaults, brush pack and any embedded look. Both programs become one editable field with a single host operation, review and undo step. No additional file is needed in the editor.

In an empty folder with copies of the named sources, try these author commands after the CLI is built.

```text
craft-ext combine Harbor.json --blend Prism.json --id studio.example.estuary
craft-ext combine Bridge.json --blend Pendulum.json --id studio.example.ribbon
craft-ext combine Dust.json --then Copper.json --id studio.example.warmrepair
craft-ext combine Bridge.json --appearance Spindle.craftplugin --id studio.example.procession
craft-ext combine Texture.json --replace Tritone.craftplugin --id studio.example.ink
craft-ext pack studio.example.estuary.json
```

- **Blend outputs** evaluates both branches on the same input. A new **Program blend** slider mixes their normalized outputs. At 0 it selects the base and at 1 the imported branch. [Estuary](../examples/recipes/Estuary.json) turns a Portrait split tone into one branch of a portable Grade. [Ribbon](../examples/recipes/Ribbon.json) uses a Beacon light path to position cubes in Formation. Its 32 blocks fit both the original and expanded budgets.
- **Run after** passes the first RGB result, clamped to 0–1, to every `source` in the next program. The second program must use the input. Position and raster inputs stay local to Portrait. They always refer to the original selection, even in a second program.
- **Copy appearance** takes the tint and shape dependencies from a [multiple-output program](#path-tint-and-shape) of the same operation. The current path and native settings stay in place. Unused controls and blocks are removed. In Rust, use `Combine::Appearance`.
- **Replace blocks** brings just the donor program into the base, including a base with no existing blocks.

Grade, Mend and Portrait share RGB. Beacon, Formation and Drift share normalized sampling along a path. For the latter three, check the meaning of the output axes in the [adapter table](#inputs-and-results) before reusing the program. Pulse and Dialogue each accept programs only from the same operation. Only RGB supports **Run after**.

In the SDK use `base.combine(&donor, Combine::Blend)?` or `base.combine_bytes(data, Combine::Then)?`. Choose `Combine::Replace` to replace the field. The CLI starts the new ID at version 1.0.0. The SDK and Studio keep the base identity until you edit it. Choose an ID you own. Duplicate names and control labels gain numbered suffixes. A numbered field with per-channel sliders needs manual JSON editing. The same limits of 128 blocks, 32 controls including at most 8 color pickers, and 64 KiB still apply. The extra normalization and blend blocks count toward those limits.

### Reuse a calculation with named inputs

A **fragment** is a local, editable calculation with one vector output. Connect it to an existing block in any operation. The selected block feeds the fragment and its previous consumers receive the new result. Inserting after the final single output makes the new calculation the result. For an `outputs` program select one of the branches that feeds it.

In Studio open **Grade → Harbor → Edit blocks**. Select **graded**, choose **Fragments… → Examples… → Shelter** and connect **clean** to **rgb** and **styled** to **graded**. Inspect **Calculation** and choose **Insert and preview**. Adjust **Shadow floor** and **Full effect**. Choose **Keep program** or **Cancel**. To save your own version select **protected → Fragments… → Save this branch as a fragment** and check **rgb** and **graded** as inputs. Everything upstream of those inputs stays with Harbor. A saved fragment is independent of later changes to your draft.

| Fragment | Start with | Insert after | Connections | Result |
|---|---|---|---|---|
| [Shelter](../examples/fragments/Shelter.fragment.json) | Harbor | graded | clean=rgb styled=graded | [Quay](../examples/recipes/Quay.json) protects deep shadows |
| [Return](../examples/fragments/Return.fragment.json) | Pendulum | time | progress=time | [Rebound](../examples/recipes/Rebound.json) eases the light back to its start |
| [Ceiling](../examples/fragments/Ceiling.fragment.json) | Panel | gate | signal=loud weight=gate | [Crest](../examples/recipes/Crest.json) ignores votes at or above an RMS limit |
| [Terrace](../examples/fragments/Terrace.fragment.json) | Impression | flat | value=flat | [Screenprint](../examples/recipes/Screenprint.json) limits the wash to discrete tones |

From a work folder with copies of the editable sources, use the local author CLI after building it.

```sh
craft-ext fragments
craft-ext insert Harbor.json --after graded --fragment @Shelter --id studio.example.quay clean=rgb styled=graded
craft-ext fragment studio.example.quay.json --output protected --inputs rgb,graded --name Shelter
craft-ext insert Harbor.json --after graded --fragment studio.example.quay.protected.fragment.json --id studio.example.harbor2 rgb=rgb graded=graded
craft-ext insert Pendulum.json --after time --fragment @Return --id studio.example.rebound progress=time
craft-ext insert Panel.json --after gate --fragment @Ceiling --id studio.example.crest signal=loud weight=gate
craft-ext insert Impression.json --after flat --fragment @Terrace --id studio.example.screenprint value=flat
craft-ext pack studio.example.screenprint.json --for photocraft
```

The source schema is `craft.fragment.1`. A file contains `name`, `inputs` and a named `program` alongside `schema`. Choose 1–8 distinct named vector inputs. Every input and every calculation must feed the final line. Inputs and calculations together must fit within 128 blocks and 16 KiB. Use math, constants, sliders and color controls. Pass any source, raster read, microphone measurement, frame signal or layer time through an input. Fragments cannot open files, call other fragments or request access to editor data.

```rust
use craft_plugin::author::{Draft, Fragment};

fn shape(draft: &Draft) -> Result<Draft, String> {
    let ease = Fragment::new("Ease", &["progress"], &[
        "low = value 0", "high = value 1", "phase = smooth low high progress",
    ])?;
    ease.insert(draft, "time", &[("progress", "time")])
}
```

Use `Fragment::extract(&draft, "Shelter", "protected", &["rgb", "graded"])` to export a branch. Use `source()` and `Fragment::read` for round trips. Block names become the new input names. During insertion connect every port exactly once to the selected block or an earlier one. At least one connection must use the selection. The inserted calculation receives those vectors as they are, including negative or out-of-range intermediate values. Only the final field result is clamped.

The author tools expand the calculation in place and rename conflicting variables or control labels. Existing variations inherit defaults for new controls. Insertion must fit the destination's 128 blocks, 32 controls and eight colors. An editor receives a single self-contained recipe through the existing review and permission checks. The fragment file stays out of the package.

### Repeat a calculation

In Studio open Prism, edit blocks, select `luma` and choose Fragments → Examples → Contour. Connect `signal` to `luma` and set Passes to 3. The first pass adds five blocks. The next two add three each. All three use the same Fold rate and Fold shift controls. Inspect the new result, change the slider defaults and keep the program.

The equivalent CLI operation writes a new draft under your ID.

```sh
craft-ext iterate examples/recipes/Prism.json --after luma --fragment @Contour --feed signal --passes 3 --id studio.example.facets signal=luma
craft-ext pack studio.example.facets.json --for photocraft
```

Rust authors can call `fragment.iteration_cost("signal", 3)?` before `fragment.iterate(&draft, "luma", &[("signal", "luma")], "signal", 3)?`. The feedback input receives the previous result on passes two through eight. Other inputs keep their original connections. The author tool emits independent calculations once and only repeats the dependent expressions. Every downstream use of the selected block receives the last result. The 64-block and work limits apply to the expanded program. There is no loop instruction or retained state in the editor.

### Save several variations in one package

Start with [Duet](../examples/recipes/Duet.json), a portable Grade. **Indigo**, **Rosewood** and **Sage** set both color pickers and three sliders together. Each choice replaces all package controls. The user can refine them before the next preview. The reviewed operation, brushes, native settings, selected target and permission stay fixed.

In Studio, open **Package controls → Variations**. Name the current set and click **Capture**. **Use** copies a choice into the current defaults. Change a value and click **Update** to replace that choice. **From source…** copies only the control defaults of another editable source for the same operation. Use **Undo edit** to reverse an edit. Save the source and export once for all choices.

For a CLI example, copy Duet.json to a working folder. Change its defaults in a second file called Autumn.json. Keep control labels and types identical.

```text
craft-ext variations Duet.json --add Autumn Autumn.json
craft-ext variations Duet.variations.json --use Autumn
craft-ext pack Duet.variations.variations.json
craft-ext inspect Duet.variations.variations.craftplugin
```

Each command writes a fresh file beside its input. Omit Autumn.json to capture current defaults. Use `--update Autumn` or `--remove Autumn` for an existing name. In Rust use `base.with_variation("Autumn", &other)?`, `base.use_variation("Autumn")?`, `base.update_variation("Autumn")?` or `base.without_variation("Autumn")?`. Each returns a checked draft.

In source, add a top-level `variations` array with up to 12 entries. Use one unique name of 1–32 characters per entry and supply every control by its exact label. Omit empty groups.

```json
{
  "name": "Indigo",
  "sliders": { "Black point": 0.09, "Mix": 1, "White point": 0.85 },
  "colors": { "Shadows": [0.015, 0.04, 0.17], "Highlights": [0.7, 0.9, 1] }
}
```

A different label, type or out-of-range value blocks packing. When working in the block editor, choices follow surviving labels of the same type across reorder or extraction. New controls use their defaults. Removed or renamed controls lose their old values. A choice with no surviving values is removed. **Replace blocks** clears the base choices. Edit all affected entries together in JSON to preserve values during a rename.

Try [Transit](../examples/recipes/Transit.json) for a light with coordinated path and tint or [Impression](../examples/recipes/Impression.json) for outlines. [Panel](../examples/recipes/Panel.json) offers three Dialogue detector settings under **Adjust detection…**. Inspect those controls before recalculating. Recalculation replaces manual camera choices.

### Turn two variations into a transition

In Studio, open Panel and choose **Edit blocks → Transition between variations**. Choose **Host lead** and **Guest lead**, select **Ease by clip time** and click **Preview transition**. Inspect the Mix blocks for the two microphone weights. **Cancel** restores Panel. **Keep program** makes one undoable edit. Set a new ID and save to a new file to keep both sources.

The CLI creates a new source at version 1.0.0. From a folder with copies of the example JSON files, use the following commands.

```text
craft-ext transition Panel.json --from "Host lead" --to "Guest lead" --smooth --id studio.example.handover
craft-ext transition Transit.json --from Glide --to Switchback --linear --id studio.example.contrail
craft-ext transition Duet.json --from Indigo --to Rosewood --slider --id studio.example.crossfade
craft-ext pack studio.example.handover.json
```

| Mode | Editable result |
|---|---|
| [Handover](../examples/recipes/Handover.json) · `--smooth` | **Transition start** and **Transition end** set the easing interval. Equal edges give a step. Reverse the edges to reverse the transition. The remaining two detector controls are shared. |
| [Contrail](../examples/recipes/Contrail.json) · `--linear` | The input directly controls all six changing parameters, including travel and streak. This uses 31 blocks. Easing this pair needs 34 and requires field v12. |
| [Crossfade](../examples/recipes/Crossfade.json) · `--slider` | One **Transition** control starts halfway between two sets of black point, white point, shadow color, highlight color and amount. Try it in all three editors. |

Linear and smooth transitions read layer time in Beacon and Drift, clip progress in Pulse and Dialogue, object order in Formation and source brightness in Grade, Mend and Portrait. Brightness is a dot product with RGB weights 0.2126, 0.7152 and 0.0722. On Portrait this adds a source read even if the original effect only used detail.

In Rust call `draft.transition("Host lead", "Guest lead", Transition::Smooth)?`. The other modes are `Transition::Slider` and `Transition::Linear`. This creates one editable graph under the current ID. The kit interpolates control **values** before the effect computes its result. A nonlinear effect can take a different path from a dissolve between rendered pictures. Shared controls keep the common value. Differing controls become pairs of numeric or RGB blocks feeding Mix. The result drops unused branches and the variations list. It preserves native settings, brushes, embedded look and the adapter's permissions. The same operation and sample limits apply.

### Make room for more blocks

Open Estuary in **Edit blocks → Share repeated blocks**. Preview the compact program. Both branches now read the same weights and brightness. **Keep program** makes the change undoable. **Cancel** restores the two separate branches.

```text
craft-ext compact Estuary.json --id studio.example.inlet
craft-ext pack studio.example.inlet.json
```

The Rust SDK exposes `draft.compact()?`. It drops unused blocks and links identical expressions under their first name. It compares ordered operands and exact floating-point bits. A later edit to a shared constant affects both branches. Live sliders and color pickers remain separate even with equal defaults. Removing unused controls also removes their saved values.

The field evaluator also shares identical calculations automatically after the editor binds its controls. It calculates invariant expressions once for the prepared kernel. The original program and its admission cost stay unchanged until you explicitly compact the source and repack.

### Extract part of a program

In [Estuary](../examples/recipes/Estuary.json), the `tinted` block mixes two colors by brightness. Preview it in **Edit blocks** by selecting that row and checking **Preview selected block**. This evaluates the branch in the base operation, including its native settings. Select **Extract selected branch** to remove the unrelated blocks and controls, or uncheck the preview box to return to the full program. **Remove unused blocks** keeps only the path to the final result. Keep or cancel the edit as a unit.

```text
craft-ext extract Estuary.json --output tinted --id studio.example.tint
craft-ext pack studio.example.tint.json
```

In Rust, `draft.branch("tinted")?` returns a new draft under the original ID. For a block editor, `Block::dependencies(&blocks, index)?` gives a 64-bit mask including the output itself. `Block::branch(&blocks, index)?` returns only those rows with reconnected inputs. The new output is last. The existing package resources and native settings remain attached.

### Draw a path or palette

Use **Draw curve** in Studio or `craft-ext new formation --id studio.example.arch --curve` in the CLI. The SDK offers `Cubic { points: [[f32; 3]; 4] }`. Use `curve.apply(&draft)?` for a new draft, `curve.blocks(operation)?` for editable instructions and `curve.sample(t)` for a point. Supply finite unit coordinates. The four control points define a cubic Bézier. Six ordinary Mix instructions evaluate the curve. `Cubic::from_blocks` recognizes that structure when reopening a source or a package fork.

[Bridge](../examples/recipes/Bridge.json) places cubes along an xyz curve. Beacon uses the same shape as a light trajectory with brightness in the third channel. Drift independently remaps simulation time, particle size and intensity. [Cove](../examples/recipes/Cove.json) uses brightness to sample a palette with four color controls. Choose Grade, Portrait or Mend for that palette mode. Applying a curve replaces the program and its controls while retaining brushes and native settings. Keep the source for the original version.

### Build a program from blocks

With the `recipes` feature, import `Block`, `Draft` and `Op` from `craft_plugin::author`. Use `draft.blocks()?` to edit a source or a fork. An empty list means the operation uses its built-in behavior. Each input index addresses an earlier block, starting at zero. The last block produces the result. This example creates a variable monochrome grade from a Grade draft.

```rust
use craft_plugin::author::{Block, Draft, Op};

fn monochrome(draft: &Draft) -> Result<Draft, String> {
    let rgb = Block::new("rgb", Op::Source);
    let mut weights = Block::new("weights", Op::Vector);
    weights.value = [0.2126, 0.7152, 0.0722];
    let mut gray = Block::new("gray", Op::Dot);
    gray.inputs = [0, 1, 0];
    let mut blend = Block::new("amount", Op::Slider);
    blend.value = [0.8, 0.0, 1.0];
    blend.label = "Monochrome".into();
    let mut result = Block::new("result", Op::Mix);
    result.inputs = [0, 2, 3];
    draft.with_blocks(&[rgb, weights, gray, blend, result])
}
```

`Op::ALL` lists the palette. Use `ports()` and `help()` to draw controls. A changed block list produces a new named draft at the current API version. The original stays intact. The same parser validates every connection and slider. Keep vector-axis sliders in numbered JSON. An imported package stores indices only, so the editor synthesizes names such as `n0` when forking it.

### Write a named program

This is the complete program for a desaturation slider. Replace the starter’s
`program` array with it and change detail and tone gains to 1 for a neutral base.

```json
[
  "pixel = source",
  "weights = vector 0.2126 0.7152 0.0722",
  "gray = dot pixel weights",
  "amount = slider 0.65 0 1 Desaturate",
  "result = mix pixel gray amount"
]
```

Each line has the form `name = operation arguments`. Define a name once, before
using it. Start with an ASCII letter, then use letters, digits or underscores,
up to 32 characters. The last line returns the result. Use up to 64 lines of
256 bytes each. Use `source`, `position`, `value 0.5`, `vector 1 0 0` or
`slider DEFAULT MIN MAX Label` or `color R G B Label` for inputs. Use the lowercase operation names
from Vector fields below with earlier names as arguments. `mix a b amount`
uses three names. Each slider defaults to its variable name when no label is given.

The CLI and Rust author SDK lower names to numbered nodes before packing.
Editors receive only the bounded field and slider bindings. The Rust equivalents
are `Recipe::from_source(bytes)` and `Recipe::new(id, version, settings)?.with_program(&lines)`.
Use `craft-ext fork Prism.craftplugin --id studio.example.silk` to make an editable
copy of a recipe or reference. A fork starts at version 1.0.0 with a fresh identity
and numbered nodes. Author variable names and consent never travel with the file.

## Start with one source file

After building the CLI in the verification phase, choose `beacon`, `dialogue` or `portrait`.
Use a dotted ID you own. This example starts in an empty directory.

```text
craft-ext new portrait --id studio.example.cool
```

Edit `studio.example.cool.json`. This version reduces red and green inside a mask.

```json
{
  "schema": "craft.recipe.1",
  "id": "studio.example.cool",
  "version": [1, 0, 0],
  "api": [1, 2],
  "settings": {
    "Portrait": { "radius": 3, "detail_gain": 1.0, "tone_gain": 1.0 }
  },
  "field": {
    "version": 1,
    "nodes": ["Source", {"Constant": [0.9, 0.95, 1.0]}, {"Mul": [0, 1]}]
  }
}
```

```text
craft-ext pack studio.example.cool.json
craft-ext inspect studio.example.cool.craftplugin
```

Pack validates the declaration, encodes one stored `craft.v1` member and reads it back.
It writes beside the source. Choose a new source filename when a different output already
exists. Inspect prints the ID, version, SHA-256 digest, controls and requested capabilities.
The digest identifies bytes. It makes no claim about the creator.

For typed Rust authoring, depend on the kit's `craft-plugin` crate with feature `recipes`.
The [author module](../crates/craft-plugin/src/lib.rs) exports `Recipe`, `Settings`,
`Field`, `Node` and `PackFile`. Build the same declaration with `Recipe::new`, assign
optional resources, and use `pack()?` to get the file bytes. Only data travels into the editor.
No author-supplied Rust, library, Wasm, file path or network request is accepted in this format.

## Open the result

Choose your file in the appropriate dialog. The package starts Off. Check the ID,
version, digest, permission and selected target. Enable explicitly, preview, then cancel
unchanged or apply once. A changed file needs a new import. An edit or target change
requires a fresh review. An imported file is never consulted again during that grant.

| Editor and native target | Menu | Simple example | Custom computation |
|---|---|---|---|
| EffectCraft, one unlocked visible layer at the current frame | Effect → Plugin Package… | [Arctic](../examples/recipes/Arctic.json) follows cool highlights | [Orbit](../examples/recipes/Orbit.json) projects a tilted orbit and bakes native position and brightness keys |
| FilmCraft, one normal-speed multicam clip, two shown cameras with synchronized embedded microphones, 48 kHz sequence | Clip → Multi-Camera → Dialogue… | [Roundtable](../examples/recipes/Roundtable.json) holds longer shots | [Interview](../examples/recipes/Interview.json) favors the starting camera and blocks switches during the first 8% and last 5% |
| PhotoCraft, selection on an unlocked RGB8 pixel layer | Filter → Plugins → Plugin Package… | [Texture](../examples/recipes/Texture.json) lifts detail | [Moon](../examples/recipes/Moon.json) reconstructs depth from a disk, normalizes its surface and shades it with a directional light |

The editor owns preview, adoption, undo and save. EffectCraft stores ordinary effect
properties. FilmCraft proposes only picture edits and keeps master audio. PhotoCraft
applies the reviewed full-resolution RGB result and retains native opacity. Reopening
a saved edit needs no grant. A new invocation always does.

Each editor enables just its own `craft-plugin-lab` feature (`beacon`, `dialogue` or
`portrait`) with default features disabled. The full lab and demos stay available
to developers. The kit admits up to two active preview workers per process so
closing and reopening a dialog cannot leave an unlimited number of jobs running.
Cancel drops the right to apply immediately. A native decoder may take longer to stop.

## One color plugin in three editors

```text
craft-ext new grade --id studio.example.seaport --controls
craft-ext pack studio.example.seaport.json --revision
craft-ext cube studio.example.seaport.json
```

Try [Harbor](../examples/recipes/Harbor.json) for a warm highlight and cool shadow balance.
The same package opens in EffectCraft **Effect → Plugin Package…**, FilmCraft
**Clip → Color Grade Plugin…** and PhotoCraft **Filter → Plugins → Plugin Package…**.
The optional third command exports the default correction as a standard `.cube` file beside
the source. The plugin itself needs no sidecar.

### Make a plugin from a color table

[The Dusk cube](../examples/recipes/Dusk.cube) is a small editable example with blue shadows and warm whites. Starting in an empty folder with a copy of that file, use these commands once the CLI is built.

```text
craft-ext from-cube Dusk.cube --id studio.example.dusk
craft-ext pack studio.example.dusk.json
craft-ext inspect studio.example.dusk.craftplugin
```

This uses neutral contrast, saturation and full strength. Use your own ID for a new plugin. To put a look before an existing color program, use `craft-ext lut Harbor.json --attach Dusk.cube` and pack `Harbor.with-lut.json`. The program keeps its controls. Use `craft-ext lut Harbor.with-lut.json --detach` for a separate copy without the look. The `cube` command exports the entire default correction, including any program. Applying that export as an input to the same program would apply it twice.

In the Rust SDK use `Draft::from_cube(id, bytes)?`, `draft.with_cube(bytes)?` or set `recipe.lut = Some(Lut::from_grid(edge, &rgb)?)` with API 1.12. The grid is red-fastest, then green, then blue. Use `recipe.grade()?.cube()` to export the result.

Choose one normalized 3D SDR cube with 2–65 points per axis. Use UTF-8, a single `LUT_3D_SIZE`, optional quoted title, comments and optional unit domain headers. Supply exactly one RGB triple per sample with each channel in 0–1. No 1D shaper, log conversion, extended range or external resources. The reader accepts up to 12 MiB, 300,000 lines and 4 KiB per line.

Import resamples once by trilinear interpolation and rounds each channel to 16 bits. Fine color detail can change. The optional `lut` string holds 4,913 RGB triples with four lowercase hexadecimal digits per channel, most significant first. Its 58,956 bytes count against the 64 KiB declaration cap. The 3D look travels inside the package. Only author tools parse the original cube. An editor must advertise the LUT capability before consent.

### What a grade computes

Grade takes normalized, straight SDR RGB in the host's channel encoding.
Saturation scales the difference from luma (weights 0.2126, 0.7152 and 0.0722).
Contrast pivots at 0.5. Both range from 0 to 2 with 1 neutral. An embedded look, if present, maps the clamped RGB triple. The optional field sees
the result through `source`, without time or position. Strength (0–1) mixes the
correction back onto the input. The kit evaluates a 17 × 17 × 17 table, red varying
fastest. The expression runs only for those 4,913 samples.

EffectCraft embeds the table in the layer effect and FilmCraft stores it with the
project and references it from the clip. PhotoCraft interpolates directly on the
selected pixels, then blends coverage and preserves opacity. The table operates on
the numerical RGB values supplied by each editor. Profile conversions, working
encodings and native interpolation can differ. Compare identical source colors
in matched SDR projects before relying on cross-editor appearance. Out-of-range
values clip. No HDR or wide-gamut equivalence is claimed.

## Brush-driven repair

```sh
craft-ext new mend --id studio.example.spots --controls
craft-ext pack studio.example.spots.json
```

[Dust](../examples/recipes/Dust.json) includes dust-speck and hairline brushes.
Choose a visible, unmasked root RGB8 layer at normal opacity in PhotoCraft.
Select the mark **and** clean surroundings, then open **Filter → Plugins → Plugin Package…**.
Import, enable, preview the source, paint damage and preview again. Only painted
pixels within the selection contribute to a new raster layer. Clear or undo a
stroke to adjust the mark before applying. Source pixels stay on their original layer.

Mend searches eight directions in the immutable source. Search stops at selection
gaps, transparent pixels and the chosen reach. Two clean directions are required.
Opposite pairs with similar color and short distances are preferred. Texture mixes
toward one nearby donor. The optional field then colors this estimate. Strength,
selection and brush coverage determine patch alpha. One pass allows 262144 painted
pixels, 32 × 1024² donor probes and up to 384 PhotoCraft tiles. Choose a smaller
repair if a limit is reached. This is a local repair tool for spots and scratches.

## Native 3D formations

Choose **Formation** in Studio or use `craft-ext new formation --id studio.example.coil --controls`.
The [Helix program](../examples/recipes/Helix.json) uses the same vector instructions as
image and microphone programs. Each result places one solid. The number of solids,
their geometry, size, spans, rotation, endpoint colors and material are typed settings.
Without a field the kit uses a ring with alternating depth. Studio uses a low-polygon
perspective preview for layout. It does not simulate the editor's materials, lights or camera.

Use **Effect → Plugin Package…** in an existing Advanced 3D composition with a
single visible unlocked effect-capable layer selected at the playhead. Review
the count and primitive type. After consent, adjust the spacing or controls
and check the private composition frame. Apply creates a block of editable
primitive layers above the selection with the same in and out points. One Undo
removes the block. The package cannot switch the renderer, read a model file,
open a texture or change a camera.

## Correct flicker in a short shot

Create a Pulse recipe with `craft-ext new pulse --id studio.example.light --controls`
or open the Lantern starter in Studio. FilmCraft meters scaled linear frames from
one short clip. The kit retains log brightness and relative tile brightness on an
8 × 6 grid. A large exposure jump, changing coverage or structural change splits
the shot. Within each shot, a local linear fit yields a bounded stop correction.
Only native exposure keyframes are applied. No media file is rewritten. Moving
subjects and flashes can still affect metering. Check the curve before applying.

## Animate particles

Start with `craft-ext new drift --id studio.example.spark --controls`. In Studio
scrub **Motion sample** from 0 to 64. The first output remaps simulation time, so
a decreasing segment runs the flow backwards. The next two components multiply
size and brightness. The kit advances a seeded wrapping flow in fixed steps of
1/48 s with a maximum of eight seconds. It retains at most eight whole-second
snapshots per player. Changing seed, count, speed or drag invalidates them.

EffectCraft writes editable effect controls and native time, size and brightness
keys. Lights add to the layer in linear color and respect existing opacity. Use
a visible layer at least two frames long. This is a prescribed flow without
collisions, emission masks or pressure simulation.

## Switches and named modes

Use API 1.21 and write one of these in a named program. Each takes one control slot. Studio exposes them on a Slider block.

```text
bands = integer 6 2 16 Intervals
flip = toggle 0 Negative
mode = choice 1 Ink | Process | Black | Sepia
```

A control supplies the same number in all three channels. Choices number their options from zero. Use 2–8 distinct option names and single spaces between words. A toggle accepts 0 or 1. Integer endpoints and defaults must be whole numbers within ±65536. A preset stores the number under the control label. Keep the order stable between versions. A transition between different discrete values switches at the midpoint. Every authoring line still has a 256-byte limit.

Open Press for a three-editor Grade or Chair for a microphone priority menu in FilmCraft. Try `craft-ext templates --find discrete` and inspect the package to see its numbered choices. A host must declare support for discrete controls. The previous profiles reject these packages during review.

## Two selected layers and frame neighbors

At API 1.22, start with Portal or Blink. Use a local source copy and change the ID before packaging. A declared read requires consent even if a later block discards it.

- Portrait field v9 exposes `uv` as a pixel center within selection bounds, normalized rightward and downward with zero Z. Pair continuous unit sliders labeled `Center X` and `Center Y` for a draggable handle. Use a different shared prefix for a second handle. This convention preserves numeric editing.
- `reference` requests one explicit second RGB8 layer and composites its straight color over the original target using the second layer's alpha. `refalpha` gives that alpha alone. Both are zero off the selection and at fully transparent target pixels. A transparent donor leaves the target unchanged. The final selection and brush weights apply once. Offset always reads the target. The second crop takes at most 4,194,304 pixels, subject to the field budget. No layer ID or image goes into the package.
- Pulse field v10 adds `previous` and `next` for the previous and next mean RGB, plus `previous_tones` and `next_tones` for their three tonal statistics. At either clip or shot boundary, repeat the current value. No extra decode or media handle is exposed. Blink weights the existing correction by how far the center lies from the adjacent average, then attenuates it when those neighbors disagree.
- Studio can preview two explicit local pictures or a generated pair. PhotoCraft selection v4 and FilmCraft clip v4 are the first adapters with these reads. Older profiles refuse the package.

## Camera and audio primitives

A native adapter can supply a validated `CameraFrame` after consent. Its basis is orthonormal with right, down and forward vectors. Call `project` and `unproject` with pixel coordinates from the viewport's top left and positive viewing depth. `place` converts a Formation instance from shorter-side fractions to a rigid volume centered at the requested depth, leaving rotation for the editor. There is no camera handle in the package.

For paired microphone measurements, `Tracks::regions(-48.0, 6.0, 3, cancelled)` classifies each 100 ms window by RMS. Both microphones must clear the floor and be within the specified dB difference for Both. Short runs are omitted. Each surviving interval has half-open 48 kHz sample offsets and a peak window RMS in dBFS. These are sound levels, not speaker identities. Applications must review and convert proposals to their timeline before committing.

## Native tool defaults in API 1.23

The optional `tool` object travels with a recipe and appears in review. The Rust SDK exposes `ToolDefaults`. Omit this field for the editor's standard initial values. An incompatible tool or unsupported adapter is refused before Enable. No target choice or authorization is serialized.

- Formation accepts `"tool": {"Rig":{"distance_zoom":1.35,"follow":true,"face":true,"group":true,"segments":32}}`. Distance is 0.1–20 times focal length, subject to native distance limits. Round solids use 8–64 segments. Camera distance, follow and rotation apply only when the user explicitly chooses camera placement. Try Carousel on an Advanced 3D composition.
- Dialogue accepts `"tool": {"Regions":{"floor_db":-39.0,"overlap_db":4.5,"min_windows":6}}`. Use −90 to −6 dBFS, 0–24 dB between microphones and 1–100 windows of 100 ms. Try Minutes in Studio with a paired WAV and hover the activity strip. In FilmCraft the user chooses whether to review regions and add sequence markers. These controls leave the picture cut rule alone.

## Extended math in API 1.24

Use field v11 with EffectLayerV5, PhotoSelectionV5, FilmClipV5 or FilmDialogueV4. Earlier adapters decline the new capability. A program still fits 32 assignments and 134,217,728 work units per call. The required inputs and permissions follow the actual operations in the program. Use at most one of spatial samples, object time or frame measurements. The six operations below can run in the optional pixel shader when the whole expression is eligible.

| Expression | Result | Work per sample |
| --- | --- | ---: |
| `polar p` | XY radius and counterclockwise turns measured from +X, then Z. The origin has angle zero. | 6 |
| `cartesian p` | Reverse polar, wrapping turns and keeping Z. | 6 |
| `fold p` | Mirror each component between zero and one every two units. | 2 |
| `curve t a b` | Cubic Bézier values from 0 to 1 with inner values a and b. Clamp t channel by channel. | 6 |
| `median a b c` | Middle value in each component, useful for single-frame spikes. | 4 |
| `fractal p` | Four octaves of noise with a fixed coordinate shuffle, doubling frequency and halving weight. | 52 |

Try **Vane** in PhotoCraft and drag Hub to move the center of the foil pattern. Try **Auger** on a layer spanning at least two frames in an Advanced 3D composition and change Launch and Brake to reshape the motion. In FilmCraft, **Outlier** requests the two neighboring frame measurements and lets you separately tune corrections for bright and dark jumps.

For instance, `clean = median past here future` in Pulse can use previous, meter and next. A Formation path can use `rise = curve elapsed low high` with scalar or triple inner control values. A Portrait program can rotate texture coordinates via polar, add a turn offset and call cartesian. Offset still reads only the bounded selection.

## Recipe compatibility history

The schema defines the carrier member. API 1.4 adds portable Grade settings and the RGB table adapter. API 1.5 adds Mend with a required mask painter. API 1.6 adds Formation. API 1.7 adds Pulse. API 1.8 adds Drift. API 1.9 adds vector fields v2. API 1.10 allows a brush pack on Beacon. API 1.11 adds named color pickers. API 1.12 adds an optional embedded 3D table to Grade. API 1.13 adds vector fields v3. API 1.14 adds separate path, tint and shape outputs. API 1.15 extends Pulse with native color tracks. API 1.16 adds selected raster inputs to Portrait. API 1.17 adds named variations. API 1.18 adds selected offset samples. API 1.19 adds Pulse frame measurements. API 1.20 adds Formation time. `version` is the author's release triple.
`api` is the required [major, minor] of the kit. The major must match and the requested
minor must be supported. API 1.0 supports settings. 1.1 adds Portrait fields and brush
packs. 1.2 adds motion and audio fields plus Sin and Div. 1.3 adds up to eight sliders.
For numbered fields, add a top-level `sliders` array. Each entry has `label`, `node`,
`min`, `max` and optionally `axis` (0–2). A binding targets a scalar constant
(all components equal) or a single vector component. The constant supplies the default.
Each label and target must be distinct. Limits must include the default and fit
within ±65536. The host rechecks all values before computing the result.
Use either a named `program` or a numbered `field` with optional `sliders` in the source. A host must offer every used
capability. Unknown fields, forward references, wrong adapters and unsupported versions
are refused. No silent fallback. The source is limited to 64 KiB and IDs to 64 ASCII
characters outside the kit's reserved namespaces.

| Settings variant | Required controls and units |
|---|---|
| Formation | `shape` Cube, Sphere, Cylinder or Cone. `count` 1–96 within the motion budget. `size` 0.005–0.5, `spread` and `depth` 0–1 in fractions of the shorter side. `twist` ±720 degrees. `start` and `end` RGB triples, `metallic` and `roughness` in [0, 1] |
| Pulse | `radius` 1–12 frames, `max_stops` 0.01–1.5, `cut` 0.05–2 stops of structural difference, `strength` 0–1 |
| Drift | `seed` 0–65535, `count` 1–4096 within the particle budgets, `speed` 0–1, `drag` 0–20, `seconds` 0–8, `size` 0–24 px, `intensity` 0–8, `color` RGB in [0, 1] |
| Mend | `reach` 1–128 pixels, `texture` and `strength` 0–1 |
| Grade | `contrast` and `saturation` 0–2, `strength` 0–1 |
| Beacon | `search` 0–512 px (0 is manual), `threshold` and `intensity` 0–16, `radius` 0.5–512 px, `color` three unit channels, `streak` and `ring` 0–1, `angle_degrees` −360 to 360 |
| Dialogue | `hold_windows` 5–100, `confirm_windows` 1 up to hold, `margin_db` 0–24. One window is 100 ms. Overlap must fit at least one hold and at most 600 seconds |
| Portrait | `radius` 1–8 px, `detail_gain` and `tone_gain` 0–2, neutral 1. The selection bounds must be 2–8192 pixels per side, at most 24 × 1024² pixels |

### Author color controls

Use `ink = color 0.04 0.07 0.18 Shadows` instead of a constant vector to expose a color picker. Use `Op::Color` with the same three unit values and a label in the block API. Numbered fields can include a top-level `colors` list with entries such as `{"label":"Shadows","node":3}`. Bind an entire constant once and give it a unique label. Allow up to eight pickers and 16 controls in total at API 1.25. [Tritone](../examples/recipes/Tritone.json) combines three pickers with two sliders in a grade that works across editors.

Hosts must declare support for colors. Start from `Offer::defaults()`. Edit the leading scalars and use `Offer::edit_colors` for normalized triples or `edit_srgb` for an 8-bit picker. The exact authored floats survive until a color is edited. The kit checks all channels and the full value count before evaluating the program. RGB values are numeric codes in the operation’s domain. FilmCraft’s Dialogue form accepts scalar controls only.

### Vector fields

Every node writes a three-component register. References are zero-based numbers of
earlier nodes. The last register supplies the result. Intermediate components clamp to
±65536, output to [0, 1]. Only finite constants within those bounds are accepted.

- `Source` supplies the input below. `Position` is available only to Portrait. It gives
  pixel-center [x, y, 0] in the selection bounds, centered with y up and two units
  along the shorter side.
- `Constant` takes three values. `Add`, `Sub`, `Mul`, `Div`, `Min`, `Max` and `Step`
  take two register numbers and operate component by component. Div returns zero for a
  denominator smaller than 1e−8 in magnitude. Step returns one where the second value
  meets or exceeds the first.
- `Dot` broadcasts its scalar result. `Cross` returns a vector. `Normalize` returns
  zero for lengths at or below 1e−8. `Abs`, `Sin` (radians) and `Sqrt` (negative
  input becomes zero) are unary. `Mix` interpolates two registers by a third clamped
  to [0, 1].

### Vector fields v2

Set `api` to `[1, 9]`. A named program automatically chooses the lowest field version that supports its operators. For numbered nodes set `field.version` to 2. The adapter must offer both the baseline field capability and the v2 extensions. Existing v1 programs keep their evaluation rules. All declared nodes count toward the work limit, including unused branches. The evaluator runs only nodes that lead to the result and reuses constant branches between blocks.

| Expression | Result |
|---|---|
| `x rgb`, `y rgb`, `z rgb` | First, second or third component repeated across all channels |
| `join red green blue` | Combine the first component of each input into a vector |
| `length point` | Euclidean length repeated three times |
| `rotate point angle` | Rotate xy counterclockwise by the first angle component in radians. Keep z |
| `cos angle` | Component-wise cosine in radians |
| `floor point`, `fract point` | Round each component down, or keep its remainder in [0, 1). For −0.25, these give −1 and 0.75 |
| `smooth lo hi value` | Cubic interpolation from 0 to 1 over each interval, clamped at both ends. Reversed endpoints fade down. Equal endpoints use Step |
| `hash point` | Floor xyz to a cell and mix the three signed integers into a repeatable scalar in [0, 1). All three outputs match |

Start with [Copper](../examples/recipes/Copper.json) to isolate reds across all three editors. In [Newsprint](../examples/recipes/Newsprint.json), rotate the dot screen in PhotoCraft and vary ink strength. [Scatter](../examples/recipes/Scatter.json) uses three shifted cell hashes to place 24 editable solids in EffectCraft. Try changing the seed before applying.

### Vector fields v3

Use `"api": [1, 13]` and either named assignments or a numbered field with version 3. Hosts must opt into v1, v2 and v3. All distances and light levels repeat across the three channels. Distances use the units of the input, so the same operation can measure proximity in a picture, a volume or RGB space.

| Expression | Result | Work units |
|---|---|---|
| `distance p center` | Euclidean distance | 2 |
| `box p extent` | Signed distance from the surface of a box centered at zero. Absolute components of extent give half sizes. Negative inside | 4 |
| `segment p a b` | Distance to the closest point on a finite line. A zero-length segment uses a | 5 |
| `diffuse normal light` | Cosine toward the light. Zero for back faces or a zero vector | 4 |
| `reflect ray normal` | Incoming ray mirrored across a plane, preserving length. A zero normal leaves the ray unchanged | 3 |
| `spin p axis radians` | Right-handed rotation around an axis through zero. Uses the first angle component. A zero axis leaves p unchanged | 6 |
| `noise p` | Repeatable 3D value noise in [0, 1] from cubic interpolation between eight cell hashes | 12 |

[Orrery](../examples/recipes/Orrery.json) rotates a radial arm in 3D. Try changing the tilt or the direction of the arm. [Velvet](../examples/recipes/Velvet.json) measures distance to the line between black and a chosen color to isolate related shades. [Locket](../examples/recipes/Locket.json) combines a sphere normal, diffuse light and a reflected ray. [Dapple](../examples/recipes/Dapple.json) displaces a rectangular border with noise. Adjust Frequency to change the width of the irregularities.

### Path, tint and shape

For Formation or Beacon, use API 1.14 and finish the program with `result = outputs path tint shape`. The compiler writes a version 4 field ending in `{"Outputs":[a,b,c]}` where each argument names an earlier register. All three outputs are evaluated in the same pass, with shared inputs computed once. The final block counts toward the 64-block limit. Each result is clamped to [0, 1].

| Operation | Path | Tint | Shape |
|---|---|---|---|
| Formation | Normalized xyz | Multiply the start-to-end color ramp | Size fraction with minimum size 0.005, extra pitch and roll from −180° to +180° with 0.5 neutral |
| Beacon | Normalized x and y, intensity multiplier | Multiply the light color | Radius, streak and ring fractions with minimum radius 0.5 px |

Set native color to white to use the authored tint directly. [Spindle](../examples/recipes/Spindle.json) varies 21 cubes along a coil. [Solstice](../examples/recipes/Solstice.json) uses a single pulse to change an arc of light from ember to sky blue, opening the ring as the streak fades. Varying light controls become native keys across the layer. Constant values stay editable without extra keys.

Use `draft.with_appearance()?` to add three blocks to an existing path. The initial multiplier is white and the shape leaves every native setting unchanged. A tint picker is added when control slots are available. For the evaluator, `Field::series` takes equal-sized path and `Appearance` buffers. It replaces the input time fractions with positions and writes the additional channels. The host must support all earlier field capabilities plus `outputs`. A single-output kernel refuses this program. Extract the path before blending or transferring between operations.

### Animate a 3D layout

Use **Formation → Helix → Edit blocks → Animate orbit**. In the CLI, run `craft-ext orbit Helix.json --id studio.example.revolving` beside a copy of the source. Both call `Draft::with_orbit()`. The tool wraps the existing position around a vertical axis through [0.5, 0.5, 0.5] before applying layout spread and depth. Eight free blocks are required. The sweep defaults to a full turn. With space for another control the helper adds **Orbit radians** from −4π to 4π. Otherwise edit its constant. Existing tint and shape outputs stay connected. Coordinates outside the unit cube clip at its faces.

For custom motion, choose recipe API 1.20 and write `elapsed = time` alongside `order = source`. Both are scalar values repeated across the three components. Source still means instance order. Time runs from 0 at the start to 1 at the last visible frame. Named programs using time require field v8 and the `object_time` capability. They can return just position or all three [appearance outputs](#path-tint-and-shape). Convert a timed path back to a static path by replacing time with a value before reusing it in other operations.

- [Turntable](../examples/recipes/Turntable.json) adds an orbit to Helix with forward and reverse choices.
- [Cadence](../examples/recipes/Cadence.json) uses the difference between order and time to send a wave through 19 cubes. Change **Travel** to reverse the wave or choose **Surf** to change its colors and rhythm together.
- [Blossom](../examples/recipes/Blossom.json) delays each cone by a fraction of its index. The smooth transition ends at or before the last frame, even at maximum stagger.

A Rust adapter can use `Formation::at(field, time)` for a single pose or `Formation::keyframes(field)` for all poses in frame order. Split the result with `chunks_exact(usize::from(layout.count))`. Static programs yield one pose. Timed programs yield 33 poses in matching object order. The generic `Field::timeline(objects, samples)` prepares the declared work once. Reuse `Timeline::sample` with one normalized source vector per object and an optional equal-length appearance slice. Restore input values before each call since the path result replaces them.

In EffectCraft choose an Advanced 3D composition and a visible unlocked layer at least two frames long. Enable after reviewing the new layers and keys. **Inspect motion poses** moves only the new solids over the current frame. Turn it off to review the native frame at the playhead. Apply writes the whole animation as one undo step. Changing the playhead requires a fresh review. Check quick oscillations and short spans in the native timeline since interpolation between samples can differ from the continuous expression.

### Animate color on a clip

Use Pulse at API 1.15 with a version 4 field. The final assignment is `result = outputs weights balance tone`. All registers use [0, 1].

| Input to outputs | First | Second | Third |
|---|---|---|---|
| weights | Deflicker lift weight | Deflicker lowering weight | Gate. Below 0.5 disables all seven corrections on this frame |
| balance | Temperature | Tint | Saturation |
| tone | Contrast | Highlights | Shadows |

**0.5 is neutral** for the six color and tone channels. Each value contributes `(value − 0.5) × 200 × strength` to its native setting. Saturation starts at 100%, the others at zero. Exposure retains its configured stop limit. Set both deflicker weights to zero and the gate to one for color animation alone.

[Daybreak](../examples/recipes/Daybreak.json) uses the third component of Source, clip time, to warm a scene and restore its saturation. The transition spans the entire selected clip, even across detected cuts. [Footlights](../examples/recipes/Footlights.json) instead reads the first component, measured brightness. It protects bright areas and gives dark frames more shadow detail. Rapid changes can move these tracks abruptly. Inspect them in FilmCraft before applying.

Select **Add appearance** on an existing Pulse program for neutral balance and tone, or use **Copy appearance** to transfer the six channels from another Pulse program. The destination retains its exposure weights and gate. Keep the total within 32 controls at API 1.36. The kit reads the same brightness and time inputs as exposure-only Pulse and keeps no extra pictures.

### React to a shot

Choose Pulse at API 1.19. Use one or more of the following assignment lines in a named program. The kit emits field v7 and requires the FilmClipV2 adapter with `frame_signals`. The last assignment can return just exposure weights or all seven [grading channels](#animate-color-on-a-clip). The meaning of `source` stays the same across cuts.

| Assignment | x | y | z |
|---|---|---|---|
| `average = meter` | Mean red | Mean green | Mean blue |
| `survey = tones` | Share of dark cells | Share of bright cells | Luminance range in stops divided by 12 |
| `scene = shot` | Time within this shot, 0 to 1 | First frame flag | Last frame flag |

The meter averages linear Rec.709 channels clipped to [0, 1] and weighted by opacity. The tonal survey divides the scaled frame into 8 × 6 cells. It counts occupied cells with mean luminance at or below 0.08 and at or above 0.80. Range uses the darkest and lightest occupied cells, with luminance floored at 1/4096. Pixels below 5% opacity contribute nothing. A one-frame shot returns [0.5, 1, 1]. A shot starts at the clip start or a boundary found with this recipe's cut threshold.

- [Cast](../examples/recipes/Cast.json) warms blue-heavy frames and offsets a green bias. Lower **Balance** on intentionally tinted scenes.
- [Rangefinder](../examples/recipes/Rangefinder.json) lifts shadows, rolls off highlights and reduces contrast when the measured range exceeds six stops.
- [Refrain](../examples/recipes/Refrain.json) restarts its color transition after each cut. Setting both exposure weights to zero at shot edges keeps the measured exposure there while allowing the color transition.

Hover a graph to read the measurements behind a frame. For a Rust adapter, call `Reading::measure_signals` on each scaled premultiplied linear picture after consent. Pass the readings to `Pulse::correct`. Inspect `Curve::signals(frame)` for the normalized inputs. Programs without these nodes can keep using `Reading::measure`. The lower-level `Field::metered` takes a matching slice of `FrameSignals` and an optional appearance buffer. Neither interface gives the recipe access to a decoder or media path.

### Use the selected image in a Portrait program

Choose API 1.16. Named programs that read any of these inputs use field v5 and must return a single RGB result. The adapter must opt into raster inputs. Programs can use these specific measurements without choosing pixel addresses, accessing another layer or reading files.

| Assignment | Value | Work units |
|---|---|---|
| `rgb = original` | Straight RGB from the source layer before detail or tone adjustment | 1 |
| `low = mean` | Local RGB average, rounded to 8 bits, using the native radius | 5 |
| `high = detail` | Signed RGB difference between original and mean, from −1 to +1 | 5 |
| `surface = slope` | Unnormalized surface normal [−dx, −dy, 1] with y up. Uses brightness from the four direct neighbors | 9 |
| `mask = coverage` | Selection coverage, brush coverage or one when unpainted, layer opacity | 2 |

In v5, the moving average uses opacity multiplied by selection coverage. Slope uses the same weights for brightness differences, with zero difference for missing neighbors. A brush controls the final blend separately, so changing a stroke leaves the low band reusable. The host always applies selection and brush coverage and preserves alpha. A program can use `coverage` to shape this falloff further. Every field result stays bounded to [0, 1].

In [Relief](../examples/recipes/Relief.json), scale the first two components of the normal before using `diffuse`. In [Silk](../examples/recipes/Silk.json), increase Radius and compare the local mean with the adjusted Source. [Woodcut](../examples/recipes/Woodcut.json) mixes ink and paper by detail and responds to painted coverage. Programs that do not read Source hide Detail and Tone. Radius remains available for Source, Mean or Detail.

### Sample nearby selected pixels

For **Portrait** at API 1.18, use `result = offset delta` or `Node::Offset(delta_register)`. Delta is a vector in source pixels. Positive x samples to the right and positive y samples upward. The third channel is ignored. Each axis is limited to ±64 pixels. The visible content moves opposite the direction of sampling.

```text
direction = vector 1 0 0
amount = slider 2 -16 16 Shift px
delta = mul direction amount
result = offset delta
```

Offset reads only the original raster. Multiple offset nodes cannot read each other's output as an image. Fractional offsets blend up to four source pixels. Each neighbor contributes according to its interpolation weight, selection coverage and opacity. Missing weight keeps the original center color. Selection holes, pixels beyond the rectangle and fully transparent neighbors contribute no color. Painting narrows the write mask separately. Opacity and pixels outside the write mask stay unchanged.

Try [Ripple](../examples/recipes/Ripple.json) to displace along the radial direction with a smooth falloff. [Fringe](../examples/recipes/Fringe.json) samples red and blue on opposite sides and keeps green in place. [Frost](../examples/recipes/Frost.json) drives the two components with independently shifted noise. Use variations to compare different strengths. These programs use pixel units, so compare the result on actual editor content as well as the Studio sample.

Numbered declarations require field v6 and at least one offset instruction. Each offset costs 16 work units per sample. The adapter needs both selected raster input and offset sampling. PhotoCraft opts in with `PhotoSelectionV2`. No extra image, file or network permission is available.

### Inputs and results

| Adapter | Source | Result |
|---|---|---|
| Formation | [t, t, t] where t is instance index / (count − 1), or 0.5 for a single solid. Optional [time](#animate-a-3d-layout) runs across the layer | Normalized xyz, centered at (0.5, 0.5, 0.5) and scaled by spread and depth |
| Pulse | Geometric mean brightness, unsigned correction divided by the limit, normalized frame index | Brightening weight, darkening weight and a gate. A gate under 0.5 suppresses correction. Optional [color and tone outputs](#animate-color-on-a-clip) |
| Drift | [t, t, t] for 65 samples across the layer | Fractions of the configured time, size and intensity |
| Mend | Estimated donor RGB in normalized layer encoding | RGB for the sparse repair layer before brush alpha |
| Grade | A normalized RGB lattice point after saturation, contrast and the optional embedded look | Corrected RGB for the table, before the strength mix |
| Beacon | [t, t, t] for 65 samples across the layer, t from 0 to 1 | [x, y, intensity multiplier]. Light Position offsets the normalized path. At least two frames are needed |
| Dialogue | RMS of starting and alternate microphones, then elapsed fraction | Two energy multipliers and a gate. Gate below 0.5 resets confirmation. Hold, silence floor and margin remain in force. Optional [music envelope](#shape-a-music-envelope) |
| Portrait | Normalized straight RGB8 in document encoding after tone and detail adjustment | Straight RGB, blended once under selection and brush coverage. Transparent pixels retain their RGB |

The [field evaluator](../crates/craft-field/src/lib.rs) accepts 1–128 nodes at API 1.36, with at
most 128 × 1024² work units per picture. Add the costs above and one per other
block, including constants and unused nodes, then multiply by the pixel count.
Studio and `craft-ext inspect` show the cost per sample. Portrait uses the entire
selection rectangle, even when a brush covers only part of it. Grade always uses
17³ samples. It reuses up to 96 KiB of register
storage. It has no loops in the author language, imports, arbitrary pixel reads or mutable
state. Optimizations and latency still need measurement.

### Reuse brushes

In Studio expand **Brush pack**. With the CLI you can carry Dust’s brushes to Prism.

```text
craft-ext brushes Dust.json
craft-ext brushes Prism.json --attach Dust.brushes.json
craft-ext pack Prism.with-brushes.json --revision
```

Use copies in a new directory. The source files stay unchanged. In Rust, create
presets with `BrushSpec::round` and `PackFile::new`. After changing pressure
values on the editable specs call `update_pressure()`, then use `source()` for
standalone JSON or set `Draft::brushes` before packing. Imported packs must
declare every requirement in their own bytes.

Embed the object in [retouch-brushes.json](../crates/craft-brush-pack/examples/retouch-brushes.json)
as `brushes` alongside Portrait or Mend settings. Other hosts can call `craft_brush_pack::Pack::load`
on the same standalone file. Declare `mask.paint` and, if used, `input.pressure`. A mouse-only
host can require a separate preset with both pressure coefficients zero. Format 1 allows
1–16 brushes in 16 KiB. One mask job allows 64 strokes of up to 256 points each, at most
4096 dabs per stroke and 32 × 1024² bounding-square samples in total.

[Shade](../examples/recipes/Shade.json) uses the same brush format on a Beacon. Extract its pressure-independent pack with `craft-ext brushes Shade.json`. Attach it to a portrait recipe using `craft-ext brushes Prism.json --attach Shade.brushes.json`, then pack the new `Prism.with-brushes.json`. Studio also imports and exports the standalone file. EffectCraft has no pressure input in this adapter. Choose **Bake all presets** at the current sample pressure or edit each pressure coefficient to zero for a pack that both adapters can use.

To reuse PhotoCraft presets in an EffectCraft holdout, copy these files into a clean working folder and try the following commands.

```text
craft-ext brushes Dust.craftplugin --pressure 0.65
craft-ext brushes Shade.json --append Dust.fixed.brushes.json
craft-ext pack Shade.with-brushes.json --revision
```

The first command extracts only the embedded brush pack and bakes each radius and flow at 65% pressure. Use values from 0 through 1. At zero, some brushes can be entirely transparent. The input pack remains unchanged. The second command appends the fixed presets, keeping Shade’s first brush as the default. Use `--attach` to replace a whole pack. A standalone pack, recipe source or recipe package can supply the presets. The combined pack must have unique names and still fit the count and byte limits.

In Rust use `Recipe::brush_source(bytes)?`, `file.fixed_pressure(0.65)` and `file.combined(&extra)`. Combining retains both sets of capability requirements. Only an explicit author edit can remove the pressure dependency. Importing into an editor never converts a pack.

For Beacon, stroke coordinates are on a layer-relative board with 256 samples on the longer side. The radius is in board samples. White blocks light. A stroke is checked against 256 points, 4096 dabs and 4 × 1024² clipped bounding samples before painting. Highlight tracking reads the unmodified input. The light samples coverage bilinearly only at illuminated pixels. The saved native effect holds a static run-length encoded plane. It follows the layer and does not track moving foreground objects.

## Other profiles and limits

The [bundled files](../examples/reference/) keep their canonical fixed identities.
`craft-ext reference beacon` exports one. These imports follow the same consent path.
The older fixed Glow author walk (`new glow`, `build`, `test --expect glow-a`, `pack`)
is separate. Even a matching Glow receipt stays Off and cannot start these adapters.

The [import-free Wasmtime tile experiment](../experiments/tile/README.md) stays outside
editors. Its per-tile fuel and memory limits do not settle process isolation, whole-job
limits, cancellation latency or revocation. Those are prerequisites for any executable
profile. These packages provide bounded vector math only.

## Estimate a Portrait selection

In Studio choose **Check selection size** below Review and enter the selection bounds. The suggested dimensions preserve the aspect ratio to the nearest pixel, with a minimum of two pixels on each side. This changes only the estimate. In PhotoCraft a refusal for oversized input gives the same recommendation before pixel transfer.

Use `craft-ext fit examples/recipes/Vane.json 1024 1024` or `craft-ext fit examples/recipes/Vane.craftplugin 3840 2160`. A size that exceeds the budget returns a nonzero exit status. Rust authors can call `recipe.portrait_budget()?.estimate([width, height])?`. Read `fits()`, `suggested`, `field_work` and `gpu`. The work estimate counts declared expressions, including unused ones, over the bounding rectangle before painting. It excludes native image access, separation, transfer and UI. GPU eligibility describes default settings only. Neither a fit nor a successful import grants access or guarantees hardware.

## Host-generated shaders

For Portrait, the host calls `Field::portrait_compute(width, height, radius)` after review, binding and admission. Pass the current Radius in pixels (1 through 8). Use `plan.rebind_portrait(field, radius)` on edits and request a new plan if it returns false. The radius-free `Field::rgba8_compute(width, height)` defers to CPU when a live block needs the low band. A valid graph outside the supported subset returns `Ok(None)` for CPU rendering. Invalid input returns an error. The optional craft-pixel-gpu adapter implements the host side for Studio and PhotoCraft. Use straight RGBA8 with neutral detail and tone. Call `selection.render_using(&pass, paint, None, Some(&craft_pixel_gpu::Gpu), cancelled)` after opt-in and check `output.accelerated`. The CPU takes over if the operation or driver is unavailable. The package cannot supply a shader, a binding name or device code.

The plan exposes generated WGSL, dispatch counts and 2,064 bytes of little-endian uniforms. Bind packed RGBA8 source at 0, output at 1, uniforms at 2, an explicitly requested same-size reference at 3 and one packed u32 per pixel at 4. Binding 5 supplies a separately approved second reference and binding 6 supplies the Grade lattice when requested. The third dimensions word carries reciprocal short-side bits for field position. The fourth carries the unsigned radius for a live low band. The low byte of binding 4 is selection coverage and the next byte is paint coverage (255 without paint). The host clears unselected and transparent RGB before upload. The shader intersects the two masks once at the end. One invocation shades one pixel. Uniforms hold dimensions and numeric constants, independent of shader source. The plan admits up to 4,194,304 pixels and obeys the source field work budget. Position, UV, reference, coverage, arithmetic, comparisons, geometry, noise, lighting, slopes and bilinear offsets are supported. Mean and Detail share one window on the Portrait path. Frame signals and multiple outputs are outside this pixel path. Compare both backends before relying on threshold-sensitive math. A submitted dispatch can finish after cancellation, but cancelled results never reach Apply. Do not infer a grant from a successful lowering.

### Mean and Detail in a GPU preview

Use `low = mean` for a softened color or `high = detail` for the signed residual. For example, subtracting Detail from Mean softens fine contrast further. Keep Tone and Detail gains at 1 for GPU eligibility. The Detail block reads the original pixels independently of the Detail gain.

The host clips the square window to the selection rectangle. Each tap has integer weight `(alpha × selection + 127) / 255` with division rounded down. Paint affects the destination blend only. For each channel the host divides the weighted sum by total weight, rounding half up. A zero total keeps the center color. Mean divides those bytes by 255. Detail subtracts them from the original bytes **before** dividing by 255. Neither changes alpha.

A live low band adds `(2 × radius + 1)²` taps per pixel to the GPU work check, once even if several blocks use it. The complete rectangle times the sum of declared field cost and taps must fit 134,217,728 units. A large window can therefore switch a valid preview to the CPU moving average. PhotoCraft also limits GPU comparison to 2,097,152 pixels and verifies drafts against CPU output before adoption.

## Focus a Portrait adjustment

Use `craft-ext focus examples/recipes/Prism.json --id studio.example.focus` or Rust `draft.with_focus()?`. This adds normalized selection coordinates, a named XY pair, a radius, a feather width and a smooth mix back to original color outside the oval. The result uses four additional controls and at most fourteen additional blocks on an existing program. The effect is clipped to the display range before feathering so bright intermediate values cannot overpower a partial fade. Saved variations keep their other values. Edit the source or connect ordinary blocks to change the shape. Studio and PhotoCraft recognize the paired sliders. `Draft::set_point` updates both axes together or leaves the draft unchanged.

## Shape a music envelope

Choose **Dialogue → Underscore** in Studio. Compare **Even mix** with **Quick return**. Hover over the curve to read the reduction at a given time. The threshold and maximum drop in Studio affect the sample only. Use the generated conversation or choose your own microphone sample.

To extend another Dialogue recipe, use **Edit blocks → Add ducking**, call `Draft::with_ducking()` in Rust, or run `craft-ext duck Chair.json --id studio.example.music`. This adds nine blocks and keeps the camera rule. A plain detector receives neutral votes. Five ordinary sliders control depth, attack, release and the two microphone weights. If there are fewer than five free control slots, the remaining settings become editable constants.

At API 1.26 finish the program with `result = outputs votes mics fade`. Every output is a normalized triple. The first still controls picture voting. The second multiplies each microphone RMS by the corresponding weight and uses the louder result. Its last component must reach 0.5 to allow a dip. The third sets a fraction of the artist’s maximum reduction and two fade times. Each time maps linearly from 100 ms to 1 second. Analysis uses one pass over up to 6,000 windows of 100 ms. Fade limits apply at window centers. The first and last samples stay at the original volume and the curve can contain at most 2,048 keys.

FilmCraft requires the V6 Dialogue picker. Select a multicamera picture and one eligible background audio clip. Review both microphone permissions and the separate Volume permission. Use **Adjust detection** for the package controls and **Review audio ducking…** to preview the exact keys before applying one edit. The field receives only the two levels and progress. It cannot inspect the background audio or choose the destination. Skipping Volume permission leaves picture and marker review available.

## Planar contacts for Motion

Recipe API 1.31 requires EffectLayerV11 for simulation v2. Set a disc radius in `layer_radius` between 0.005 and 0.25, turn off text-only mode and set the third components of gravity and velocity to zero. A radius of 0.05 in a 1920 × 1080 composition means 54 pixels. The origin is the composition center, positive Y points down, and each unit spans the shorter dimension. Give every pivot clearance above the floor. Version 1 stays specific to 3D Formation.

The native host supplies `LayerPlane` to `Motion::simulated_tracks` only during an approved preview or commit. The expression sees the same progress inputs as ordinary Motion. Anchoring requires two or more layers. Tethers connect consecutive pivots at their starting separation. Collision checks use circular proxies, even on irregular artwork. Use zero travel for exact disc poses. Authored entrance offsets and fades run after the solver, including on a pinned body.

One to twelve bodies, 33 samples and eight substeps between samples give at most 16,896 pair checks and 792 keys. The solver checks cancellation each substep and rejects excursions beyond eight short sides. Contacts are discrete and fast motion can tunnel. The first selected layer sets the visible span. Shortening the span speeds up playback. Native interpolation and sparse keys can change the path between samples.

## Timing · API 1.33

Choose Timing in Studio, or run `craft-ext from RippleTime --id studio.example.my-stagger` and edit the JSON. Use `craft-ext pack studio.example.my-stagger.json --for effectcraft` on the edited file. Studio shows six example selection items with 48-frame spans. The native v13 layer adapter checks your actual selection. Other hosts refuse Timing.

| Start with | Change |
|---|---|
| [RippleTime](../examples/recipes/RippleTime.json), [Upbeat](../examples/recipes/Upbeat.json) | Stagger layers by selection rank or shift all by one amount |
| [Relay](../examples/recipes/Relay.json) | Sequence durations in order from the first item, with a signed gap before each following item |
| [Headroom](../examples/recipes/Headroom.json), [Countdown](../examples/recipes/Countdown.json) | Shorten the head or tail, leaving source timing in place |
| [KeyWave](../examples/recipes/KeyWave.json) | Move selected transform keys while preserving their order |
| [GlideKeys](../examples/recipes/GlideKeys.json) | Write zero-speed temporal handles with separate incoming and outgoing influence |
| [EchoEase](../examples/recipes/EchoEase.json), [EchoValue](../examples/recipes/EchoValue.json) | Transfer easing or a value from the first selected key to the remaining keys of the same property kind |

`Timing::steps` runs the bounded expression once per item. Source repeats selection rank from 0 to 1 across the three lanes. A single item gets 1. For a signed frame limit of ±600 or less, X scales the shift, trim or gap. Trims require a nonnegative limit. For easing, XY set influence from 1% to 100%. Reverse changes rank and sequencing order. The host keeps values and property identifiers private. Direct transfers disallow programs, reverse order and frame offsets. There is no system clipboard access.

The editor limits one grant to 32 layers and 128 selected transform keys. It checks the key references, ordering and target again at preview and Apply. Check the change list before committing. Layer timing also affects any audio belonging to those layers. No hidden or locked layers, key collisions, crossings, roving keys or expression tracks. Save the project with ordinary layer times and native keys.

### Find an expensive optical pass

Run this locally with an editable Grade recipe or its packed file.

```sh
craft-ext profile Aureole.craftplugin 1920 1080 --allow-synthetic
```

The CLI binds the reviewed defaults and renders a generated linear Rec. 709 ramp with partial alpha and one HDR light. It opens no editor or project. The flag authorizes only this generated frame. Each row times the CPU through the indicated pass, starting at the beginning of the stack. Rows are cumulative. Do not sum them. First and repeat include input generation and the global grade. Hashing runs outside the timed section and a repeat mismatch stops the command. The byte count covers one float RGBA plane. A render can need several planes and scratch storage. Use an optimized build for performance work.

The command checks the normal optical size limits and requests cancellation after 90 seconds. Start small for expensive filters. This probes the shared math only. Use the target editor to check masks, colour management, GPU fallback, encoding and whole-job timing.
