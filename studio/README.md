# Craft Plugin Studio

A standalone Rust desktop editor for the kit’s data-only packages. Its own workspace
keeps windowing, file dialogs and rendering dependencies out of the kit CLI and
editor adapters.

Open **Templates… → Browse and preview… → Showcase** to explore [ten examples per editor](../docs/showcase.md). Remove the Showcase filter to see every compatible template.

## Combine native packages

Choose **Build suite…**. Enter a suite ID in a namespace you own, a title and a three-part version. Choose **Add packages…** to select 2–16 single-entry native `.craftplugin` files with distinct IDs. Suites cannot contain other suites. The whole declaration must fit in 64 KiB.

Use **Up**, **Down** and **Remove** to edit the order. Check each entry’s permission, host, required selection and any reason it is unavailable. Studio keeps the bytes you inspected. Remove and add a file again to pick up changes on disk.

Choose **Save suite as…** and give it a new filename. Existing files stay intact. Saving grants no access. **Back to recipe** returns to your open work and asks before discarding unsaved suite changes.

## Design a native tool

Choose **Tool designer…** and pick one of the [starter keys](../docs/tool-authoring.md) under **New**. Use **Open tool JSON…** for other examples or saved drafts. Your recipe stays open. Give a new tool its own package ID and increase the version for revisions.

Edit the defaults or choose **Advanced JSON** and **Use JSON**. To change operations, start another tool. Check the target, selection and permission, then choose **Save JSON and .craftplugin…** in a fresh folder. Reopen the JSON to revise it. An unavailable target shows its refusal reason. Saving leaves the tool Off. Editors with a route ask for consent separately.

## Design a title card

Choose **Card designer…** in the toolbar. Start with **New Guest Card** or **Open card JSON…** to edit [Guest Card](../examples/cards/GuestCard.json) or [League Score](../examples/cards/LeagueScore.json). Your recipe stays open behind the designer.

Give a new card its own package ID. For a revision, increase the version and keep both control IDs stable when renaming labels. Try text and badge visibility on the right. **Reset to defaults** follows the saved fields again. Trial values stay out of the package.

Choose **Save JSON and .craftplugin…** and pick a fresh folder. Studio checks both files and refuses to replace different content. If interrupted, retry the same card in that folder. Reopen the JSON to edit it.

EffectCraft, FilmCraft and PhotoCraft require a build with card support and two compatible editable properties on an existing target. Map the headline and badge in the editor, review the scope and check the native layout before applying. Studio grants no access.

## Save a sample without opening a window

Run `craft-plugin-studio --sample recipe.json new-folder` using a new output directory. The command uses only Studio’s generated inputs and defaults. It writes `sample.json` last, with the package SHA-256, controls and result. Picture results include before and after PNGs. Formation gets a scene PNG. Pulse reports per-frame curves and shot boundaries. Dialogue reports levels, camera decisions and optional Volume keys. A failed save may leave a partial directory. Choose a fresh name to retry.

Generated single-layer offset examples include isolated bright and dark pixels. Three-layer examples get aligned bright and dark copies. These changes never affect media you open yourself.

## Run Studio

Build the package in this directory using its lockfile
and open the resulting `craft-plugin-studio` executable.

## Try a panel directly

From the kit folder, open a recipe with `studio/target/debug/craft-plugin-studio --panel examples/recipes/Chromapath.json`. **Try panel** places the interactive panel beside the sample. **Design controls** switches to its layout without losing the values. **Separate preview window** puts the panel and a copy of the sample in a resizable window on supported desktops. **Reset visible** in this preview restores listed values to their state on entry. **Cancel** discards the whole edit. Use `--open` for packages with no scalar controls. Dialogue opens the form designer.

In a Formation preview, use **View zoom** to magnify the current image up to 4×. Drag or focus the image and press the arrow keys to pan. Double-click or choose **Fit** to see the full image. This reuses the existing preview texture, so it leaves the simulation, output resolution and exported layout unchanged.

For a PNG showing the first visible page with the generated sample and destinations, run `studio/target/debug/craft-plugin-studio --snapshot examples/recipes/Chromapath.json first-look.png` from the kit directory. This opens a temporary Studio viewport, waits for the sample and saves only its own window. Use a new filename. The desktop must support window creation. The image shows what fits in the viewport. Native application controls and media stay outside the capture.

## From source to editor

Drop a single local file on the main workspace or launch `craft-plugin-studio --open path/to/look.json`. A JSON recipe keeps its ID. Opening a `.craftplugin` forks the recipe with a fresh example ID. A `.cube` starts a Grade. Set your own ID before exporting. Finish any block or source edits first. Unsaved changes require confirmation before switching drafts.

Choose **Save for editor…** and a compatible editor. Pick a folder to save editable JSON and a matching `.craftplugin` with a digest suffix. The same check is available through [craft-ext verify](../docs/plugin-author-path.md#make-your-first-editable-package). The editor still opens the package Off. If the ID and digest already exist with different source bytes, choose another folder. An interrupted export can be repeated without replacing files.

Try **Firelight** and select **Preview through → 1 · Diffusion** to inspect the first light. Both passes keep the field values from the complete stack. **Effective values at full resolution** shows the resulting radius, threshold, gain and other settings after the program runs. For example, Aureole’s radius of 24 pixels at 50% Spread yields a 12-pixel filter. **Full stack** restores the complete preview and package export. Inspecting a stage never changes the saved JSON.

For an optical effect, start with **Telecast** for 360 scan lines, **Radiance** for a soft glow, or **Twilight** for a glow and outline. Adjust the controls and edit the pass list. The line screen follows image height. Bands below two preview pixels display as an average. [Optical control mappings](../docs/plugin-author-path.md#resolution-aware-screens-and-soft-glow).

Choose **Bake numeric source…** to review a selected numeric function and approve a single calculation on synthetic colors or a path. **Open editable draft** loads the result. This experimental tool uses a separate bounded interpreter and never sends your sample media. See [author computation](../docs/plugin-author-path.md#custom-computation-outside-editors) for limits and system requirements.

Try **Templates… → Motion → Sail → Sample curve**. Drag the Y progress line and review the entrance. Save the points, then use **Templates… → From sample curve…** to reuse them for another operation. Try Tape for Pulse, Inkstone for Portrait and MicCheck for Dialogue. See [the channel mappings](../docs/plugin-author-path.md#draw-or-import-samples).


Use **Templates…** to start with a shipped example. Choose **Grade → Copper** for selective color, **Portrait → Newsprint** for an adjustable screen or **Formation → Scatter** for a seeded 3D pattern. Hover over a template to see what it changes. Choose your own ID before exporting.

Choose **Templates… → Browse and preview…** to try an example before opening it. Filter by compatible editor or operation. Search for a slider name, variation, block or capability. Try **animated motion**, **offset** or **shadow floor**. Switch variations, scrub a motion sample or inspect a graph. The gallery uses generated inputs and keeps the current draft and its local sample separate. **Back to draft** leaves the draft intact. **Use this template** starts a new draft with the selected variation as its defaults. If the open draft has unsaved edits Studio asks before replacing it.

Check **Review · Off** for each editor's picker, selection requirements and any unsupported capabilities. A warning still allows export for reuse in another draft. To require a specific editor use **Save for editor…** or see [Check the destination](../docs/plugin-author-path.md#check-the-destination-before-export). The editor verifies the actual layer or clip when you import.

## Move colors between effects

Open **Grade → Sunrise → Edit gradient**. Drag the middle stop or enter its position. Choose Smooth, Linear or Nearest. Double-click to insert a color. Check **Editor color picker** to expose a labeled swatch in all three editors. **Save colors…** writes just the gradient. **Keep program** records the whole edit. Cancel restores the previous program.

Try **Beacon → Lustre → Edit gradient → Load colors…** and choose the file. The light keeps its path and radius control. In **Formation → Festival**, colors follow object order. On **Portrait → Batik**, compare Detail with Radius. [Gradient inputs, limits and transfer commands](../docs/plugin-author-path.md#share-a-gradient-across-editors).

## Displace selected pixels

Choose **Portrait → Ripple**, change Phase and compare Pool with Lens. **Fringe** offsets red and blue in opposite directions. **Frost** uses a pair of noise values. In **Edit blocks**, connect a vector to **offset**. X and Y are signed source-pixel distances. Positive values sample to the right and up. [Sampling rules and limits](../docs/plugin-author-path.md#sample-nearby-selected-pixels).

## Connect a reusable calculation

Open **Grade → Harbor → Edit blocks**, select **graded** and choose **Fragments… → Examples… → Shelter**. Set **clean** to **rgb** and **styled** to **graded**. Open **Calculation** to inspect the steps. Choose **Insert and preview** to see the new shadow controls. Each step is now an editable block. **Keep program** records the edit. **Cancel** restores the original.

Choose **protected → Fragments… → Save this branch as a fragment** to reuse your own version. Check **rgb** and **graded** as the two inputs and choose a new file. In another program select the block to transform and use **Open fragment…**. The input names now match the checked blocks. Check [more examples and limits](../docs/plugin-author-path.md#reuse-a-calculation-with-named-inputs).

## Combine two programs

Open **Templates… → Grade → Harbor**. In **Edit blocks → Reuse program… → Blend outputs** choose **Portrait · Prism**. The new **Program blend** slider chooses the balance between the two branches. Keep the program, then move the slider under defaults. The source for [Estuary](../examples/recipes/Estuary.json) shows the resulting connections.

Use **Run after** for sequential RGB operations or **Replace blocks** to start from another program. Use **From file…** for your own JSON or package. The incoming program supplies only its blocks and controls. Check the base operation and resources before exporting. **Cancel** discards all block edits together. See [supported inputs and limits](../docs/plugin-author-path.md#reuse-another-program).

## Explore geometry and lighting

Under **Templates…**, choose **Formation → Orrery** and change **Tilt**. In **Edit blocks**, follow the arm into the **spin** operation. The three components of the result place a solid in EffectCraft. For PhotoCraft, choose **Portrait → Locket** to try reflection and directional shading, or **Dapple** for a noise-shaped border. Use **Grade → Velvet** to process related colors in all three editors. Each is an editable [field v3 program](../docs/plugin-author-path.md#vector-fields-v3).

## Style a path

Choose **Formation → Bridge**, then **Edit blocks → Add appearance**. The last block now takes three inputs. Select the tint and choose a color. Change the shape vector to reduce the size or turn the cubes. The original path stays connected. Select **Keep program** or **Cancel** to finish.

To animate a path, start with **Formation → Helix** and choose **Edit blocks → Animate orbit**. With eight blocks free this adds a rotation to the existing path. Scrub **Motion sample** through 0–32. **Orbit view** changes the preview camera only. Try **Cadence** to vary color and size with the motion, **Blossom** for staggered timing and **Turntable** for an editable orbit. [Animation authoring](../docs/plugin-author-path.md#animate-a-3d-layout).

To vary every cube, try **Reuse program… → Copy appearance → Formation · Spindle** on Bridge. Look for colored cubes of changing size along the bridge. The two sliders that define the donor coil are left out. To try a moving light, open **Beacon → Solstice** and scrub through the sample. Change the two colors or the pulse speed. See [path, tint and shape](../docs/plugin-author-path.md#path-tint-and-shape).

## Animate a clip grade

Try **Pulse → Cast** and hover the exposure graph. The warm and cool shots show how mean RGB controls the proposed white balance. Open **Rangefinder** to work with dark and bright regions or **Refrain** to animate from the beginning of each shot. The **meter**, **tones** and **shot** blocks are available in Pulse only. [Measurement units](../docs/plugin-author-path.md#react-to-a-shot).

Open **Pulse → Daybreak**. Move **Start** and **Finish** and hover the Temperature and Saturation tracks to read native values at each frame. **Footlights** reacts to brightness changes in the two sample shots. In **Edit blocks**, choose the last row to follow the weights, color and tone inputs. **Lantern → Edit blocks → Add appearance** keeps the original shadow gate. Change a neutral value into a vector to control its channels independently. Check the result in FilmCraft on the actual clip. [Pulse channel mapping](../docs/plugin-author-path.md#animate-color-on-a-clip).

## Use image detail and lighting

Choose **Portrait → Relief** and open a photo sample. Rotate **Light angle** and vary **Relief height**. The `slope` input follows the brightness of the image. Compare that to **Silk**, which smooths the flatter areas. For **Woodcut**, turn on the sample stroke and adjust **Soft brush falloff**. Only the measured channels used by the program need native controls. See [raster inputs](../docs/plugin-author-path.md#use-the-selected-image-in-a-portrait-program).

## Save named variations

To free block slots, open **Grade → Estuary → Edit blocks → Share repeated blocks**. Review the size change, then preview and keep or cancel. Equal constants become one editable value. Package controls remain independent.

Try **Dialogue → Panel → Edit blocks → Transition between variations**. Choose Host lead and Guest lead. Select Ease by clip time, then **Preview transition**. Inspect the two Mix blocks or cancel. **Keep program** converts the choices to one program with adjustable start and end controls. The original variations return on Undo. Save a new source and ID to keep both. See [transition examples](../docs/plugin-author-path.md#turn-two-variations-into-a-transition).

Choose **Grade → Duet**. Under **Package controls → Variations**, use **Rosewood** and adjust the two colors. Type a new name and click **Capture**. Compare two choices with **Use**, then leave your preferred defaults on screen and export. **Update** overwrites a stored choice with the current control values. **Remove** deletes just that choice. **Undo edit** reverses either action.

Use **From source…** to capture the default sliders and colors from another compatible JSON file under a new name. Native settings such as layer count and brush packs stay fixed. Choose the same control labels and types. See [variation rules and CLI commands](../docs/plugin-author-path.md#save-several-variations-in-one-package).

## Follow a calculation

Open **Grade → Estuary**, choose **Edit blocks**, select `luma` and check **Preview selected block**. Try the `tinted` and `graded` rows in turn. Each selection feeds the chosen output through the same native operation. Uncheck the box to restore the whole program. To turn the selection into the new output, choose **Extract selected branch**. The editor removes all rows and controls outside its dependencies. **Remove unused blocks** does the same for the final output. Review the result, then keep the program or cancel.

## Make a plugin from a color table

Choose **Open or fork…** and open [Dusk.cube](../examples/recipes/Dusk.cube) or your own normalized 3D SDR cube. Studio starts a Grade with neutral settings. Change the ID and strength. Use **Edit blocks** to process the mapped RGB values, then save source and export the package.

To combine an existing Grade with a look, choose **Attach .cube…**. **Replace .cube…** and **Detach look** preserve the program. Each change supports **Undo edit**. The JSON editor hides the long embedded table and preserves it on Apply. **Export grade as .cube…** bakes the full correction including the program. The package always carries its own table.

Input edges of 2–65 are resampled to 17³ with 16-bit channels. Inspect fine transitions before depending on the result. See the [input limits](../docs/plugin-author-path.md#make-a-plugin-from-a-color-table).

## Make an adjustable grade without typing a program

1. Choose **Grade**, select **With controls** and click **New**. Choose **Edit blocks**.
2. Each row names a result. Click a row to change the operator, choose an earlier input or edit a color. Try changing the `cool` vector. The last row produces the output. The sample follows valid edits.
3. Click **Add slider**. Set the control label to **Fade** and default to 0.8. The sample temporarily shows a gray image because the new slider is now the final block.
4. Click **Blend with input**. Check that **from** is `rgb`, **to** is `graded` and **amount** is the new slider. Change the default on the slider row to inspect the blend. Rename the row if desired. Connections follow the rename.
5. **Keep program** saves one undoable draft change at the current recipe API. **Cancel** restores the original. Change the package ID and release number, then save source and export the package.

**Insert before** creates an input without breaking existing connections. **Earlier** and **Later** move independent blocks. Reconnect consumers before deleting an input. A fork gets generated names for its numbered nodes. Use **Edit JSON** for vector-axis sliders. The block editor supports scalar sliders and RGB pickers. Choose **Templates… → Grade → Tritone** to edit the three colors. In another program, switch a vector block to **color**, give it a label and keep the program to expose the picker.

## Draw a curve

Open **Templates… → Formation → Bridge**. Choose **Draw curve** and drag either endpoint or handle. Adjust **Depth** for the selected point and use **Orbit view** to inspect the path. In Beacon the third channel is brightness. In Drift, choose the time, size or intensity graph and drag a handle vertically. The motion sample marker follows the preview position.

For a palette, try **Grade → Cove**. Change each stop with its color picker or edit one channel over the input brightness range. The strip shows the palette before the strength mix. Use **Reverse**, **Straighten** or **Reset curve** as needed. **Continue in blocks** opens the generated operations. **Keep program** adopts the entire edit and replaces the previous program. **Cancel** restores the original. Curve editing never grants an editor access to a target.

## Create a variation

1. Choose **Grade** and **With controls**, then **New**. Change the example ID
   to a reverse-domain name you own. Set the three release numbers.
2. Move **Cool shadows** or **Warm highlights**. Drag over the sample to
   compare before and after. The sample uses generated RGB pixels.
3. Choose **Edit program**. To add an adjustable fade, append the two lines below
   to the starter. Choose **Apply edits**. The new **Fade** slider changes the
   default in the source and becomes a native control in each editor.

   ```text
   fade = slider 0.8 0 1 Fade
   output = mix rgb graded fade
   ```

4. **Save source…** keeps named assignments and brushes in JSON. **Export .craftplugin…**
   writes the validated file whose SHA-256 is shown under Review. Use a new filename
   if the destination already contains different bytes. Source and package are saved
   separately. Exporting a package leaves unsaved source changes pending.
5. Open the file in the target editor. Compare the digest, choose the target and
   permission deliberately, then preview before applying. The sample in Studio has
   no access to an editor document and grants no permission.

## Preview on a local image

With Grade, Portrait, Mend, Beacon or Drift, click **Choose sample image…**. Choose a local 8-bit PNG or JPEG up to 16 MiB, 16,777,216 pixels and 8192 per side. Studio applies the orientation tag, flattens transparency over gray and fits the image within 384 × 384. The short side must still be at least 16 pixels. It uses the numeric channels without profile conversion. Pixel radii apply to the reduced image. Inspect full resolution, profiles and transparency in the target editor.

Use **Stroke X** and **Stroke Y** for Mend or a masked Portrait. A local image receives no synthetic scratch, dimming or search light. **Cancel load** drops a pending read. **Use generated sample** clears the picture. Opening another draft also clears it. Neither the path nor sample pixels enter the source, package, undo records or cube exports.

## Try a Pulse rule on your own sequence

Open **Pulse → Refrain** and click **Choose frame sequence…**. Select 3–360 individual 8-bit PNG or JPEG frames from one folder. Studio reads only the selected files, in filename order. Use zero-padded names such as `take-001.png`. Frames must have matching dimensions after orientation, at least 8 × 6, at most 8192 per side and 16 Mi pixels each. Each file may be up to 16 MiB. Keep the batch within 96 MiB and 128 Mi pixels. For longer scenes, export smaller proxies.

The graph fits the measured and corrected exposures. Click a frame to keep it selected while adjusting the rule, drag through the shot or hover to compare all grading values at once. **Next shot** and **Previous shot** move between shot starts. Inspect how **Color mix** changes the grade at a boundary. The selected frame and measurements stay outside your draft and package.

Studio reads one frame at a time, interprets numeric channels as sRGB without profile conversion and accounts for alpha. It keeps only measurements. **Cancel load** preserves the previous complete sample. **Use generated sample** clears the sequence. FilmCraft analyzes fresh scaled Rec.709 pictures after consent. Check the actual edit in FilmCraft, particularly near a cut or a tonal threshold.

## Try a microphone rule on your own recording

Open a Dialogue template. Choose **Choose paired WAV…** and a stereo 48 kHz PCM16 WAV with microphone A on the left and B on the right. Use 0.5–60 seconds and at most 12 MiB. The preview uses whole 100 ms windows. The last partial window is ignored. The recording needs to cover at least one full minimum shot. This is a level analysis with no playback.

The two traces show unweighted microphone levels. The strip and time list show proposed cameras. Edit the margin, hold or a program slider to propose new shots from the same measurements. The worker discards file bytes and retains only the two energy measurements per window. Use **Use generated sample** or open another draft to clear them. Source, package and undo records exclude the recording, path and measurements. FilmCraft makes fresh measurements after consent and snaps cuts to sequence frames.

## More starting points

| Starter | Sample controls | Destination |
|---|---|---|
| Grade | Original/processed divider over color ramps and shaded forms | EffectCraft, FilmCraft and PhotoCraft |
| Formation | Inspect a faceted 3D layout and scrub animated poses | EffectCraft Advanced 3D |
| Drift | Scrub a particle simulation on a dim frame | EffectCraft |
| Beacon | Scrub 65 light samples over a dim linear frame | EffectCraft |
| Pulse | Inspect exposure and color over generated shots or a local PNG/JPEG sequence | FilmCraft |
| Dialogue | Inspect generated or local microphone levels and proposed shots | FilmCraft |
| Portrait | Toggle a pressure stroke over an RGB8 selection | PhotoCraft |
| Mend | Adjust pressure and brush to repair a fine scratch | PhotoCraft |

The sample controls below the Sample heading are local viewing choices. The controls
under Defaults and Package controls are exported. The sample uses kit CPU calculations.
Editor compositing, media decoding and native layer behavior require separate checks.

**Open or fork…** resumes a JSON source or gives a reviewed package a new placeholder ID
and version 1.0.0. Give each fork your own ID. Compiled packages store numbered
nodes. **Edit JSON** exposes those nodes and the slider bindings. Keep the original
source for human-readable variable names. **Undo edit** and **Redo edit** share a history of up to 32 valid drafts in memory. Slider drags and complete block edits each make one entry. A new edit clears the redo branch. Returning to the last saved source clears the unsaved warning. Undoing an invalid edit restores the last valid draft and skips the invalid one on Redo. Opening a different source or closing clears this history.

See the [author guide](../docs/plugin-author-path.md) for the CLI, expression meanings,
resource limits, brush format and editor menus.

## Share brushes

Choose **Portrait**, **Mend** or **Beacon**, then expand **Brush pack**. Create a pack or
import presets from a standalone JSON pack, another source or a .craftplugin. **Append brushes…** keeps the current default and adds the new presets in order. Use distinct names. Select the preset in the sample, duplicate it,
adjust its size, flow, spacing or pressure response, then choose **Make first**
to use it by default. The content of a pack is embedded in the exported plugin.
**Save brushes…** writes a reusable copy for other recipes. **Detach** keeps
the recipe and restores the editor’s standard brushes. Editing a pressure
coefficient updates the pack’s pressure requirement for review.

For a traveling light behind a foreground object, open **Templates… → Beacon → Shade**. Enable **Paint a light holdout** and scrub the sample across the central stroke. The brush pack travels in the file. The artist draws the actual holdout after consent in EffectCraft. Choose pressure-independent brushes for that adapter. To reuse a pressure pack, choose the sample pressure, then **Bake all presets** under Brush pack. The draft keeps the dab size and flow at that pressure. Undo restores the dynamic pack. Save a separate copy to preserve both versions.

## Named choices, switches and number controls

Open **Grade → Press** and try Ink, Intervals and Negative. In **Edit blocks** select the corresponding slider block. Pick Slider, Integer, Toggle or Choice. Use the radio buttons to choose a default and edit up to eight option names. Saved variations use option indices, so keep the order stable. **Dialogue → Chair** uses the same controls for microphone priority and overlap.

## Two layers and adjacent frames

Open **Portrait → Portal** to reveal a striped reference inside a soft oval. Use **Choose target and reference…** for two local images. Select the target first, then a reference with matching preview dimensions. The target uses a gray backdrop and the reference keeps its own alpha. Each reduces to at most 384 pixels on its long side. Neither picture enters the recipe. Use **Pulse → Blink** with a frame sequence to compare isolated brightness jumps against the previous and next frames of each shot.

## Optional GPU samples

The separate Studio feature `gpu-preview` enables **Try GPU for this sample** on Portrait and Grade. It starts off. Try Prism or Portal at detail and tone 1, then paint part of the image. Relief and displacement also use this path when admitted. The caption names the backend. Unsupported fields, a busy device, adapter failure or refused readback use the original CPU path.

The worker dispatches an 8 × 8 compute grid against private RGBA8 inputs. It reuses the last pipeline when only control values or dimensions change. Input, output and readback buffers belong to one preview. A cancelled preview never replaces the active one. Submitted GPU work can still finish. The two-second queue wait excludes adapter setup, compilation and driver cleanup. Numeric agreement and performance have not been measured. PhotoCraft can opt into the same adapter with its separate plugin-gpu feature. Apply keeps the exact preview result.

## Place an adjustment on the image

Try **Portrait → Prism**, then **Edit blocks → Add focus** and keep the program. Choose **Focus** above the sample, click or drag and release to change both defaults in one undo step. Adjust Focus radius and Feather in the properties. Choose **Compare** to return to the original/result divider. The same interaction works on **Portal → Center**. While editing the block graph, keep changes before positioning handles. Each point uses two ordinary unit controls.

## Rig and marker defaults

In **Formation → Carousel**, enable **Include rig defaults** to edit the group's segments, camera distance and orientation choices. Studio shows the authored motion. Camera follow and the parent null need a native composition and an explicit placement decision in EffectCraft.

In **Dialogue → Minutes** adjust **Include marker defaults** and hover the activity strip to see time bounds and peak window level. The strip is independent of the proposed camera cuts. Short runs leave gaps. A local paired WAV replaces the generated microphones. Export keeps only the settings and program.

## Repeat a fragment

Select a block and open Fragments. Choose an example or a local fragment file. Set Passes from 1 to 8 and choose the input that receives the previous result. The block count includes the repeated math and a single copy of each shared parameter. Try Contour with Prism's luma and three passes. You can inspect every expanded expression before keeping it.

## Learn colors and arrange controls

Choose **Learn colors…** to start with the Marigold sample groups. Edit swatches or choose a probe and add it to Include or Exclude. Change the cluster count to split distinct shades. The signed distance margin updates with the probe. Save the swatches separately before leaving the page if you want to retrain. **Create editable draft** builds a normal Grade or Portrait program with threshold, softness, tint, amount and a mask switch. The host evaluates the fitted centers as ordinary bounded math. Tiny boundaries may soften on Grade's 17³ lattice. See the [local inference limits](../docs/plugin-author-path.md#fit-a-local-color-key).

Under **Package controls**, open **Control layout**. Select a scalar, enter an optional heading or short hint and switch to another scalar to keep editing. Continuous sliders above zero can use logarithmic editing. The numerical units stay the same. Layout keys are exact labels. After renaming a control, review its presentation. The editor retains styles for unchanged labels.

For visual packages, choose **Tab** to name a page and **Group** to name a collapsible section. Reuse the same names on related controls. Mark two adjacent controls compact to share a row. Try **Dial** or **Meter** on a continuous slider, **Button** on a switch or **Segments** on a choice. For **Pad**, select the X control of a matching pair such as Focus X and Focus Y. For **Curve**, select the first of four consecutive sliders. Both use continuous sliders from 0 to 1. The numerical inputs remain available. These layouts use API 1.36 and V16 visual destinations. Dialogue keeps its native form.

Adjust the defaults in **Panel preview** and watch the sample. Choose **Separate preview window** to see the panel at another width. **Dock preview** or closing that window brings it back. **Restore original defaults** keeps your layout edits. **Save layout** applies the whole session in one undo step. **Cancel** discards both layout and default changes.

Try **Portrait → Trio** and choose a target and two matching reference images. Drag Left and Right independently, then adjust overlap. **Formation → Crown** and **Drift → Squall** demonstrate the expanded scene budgets. Author preview uses sample data. Placement and edit permissions belong to the editor at import.

## Workspaces, formulas and reuse

### Try an effect without writing a formula

1. Choose **New formula…** in the toolbar, then **Examples → Tint shadows**. Move Mix and pick an Ink color. Drag the divider across the picture to compare the two sides. **Reset trial** restores the values in the text.
2. For a spatial effect, choose **Examples → Move a light**. Move the pad or choose Light above the image and drag the point. Switch to Compare to move the divider again. For **Arrange a coil**, scrub Motion sample and turn Orbit view. **Smooth flashes** shows exposure over time.
3. Choose **Separate preview window** to keep the controls and sample together while you edit. **Show window** brings it forward. Closing the second window or choosing **Dock preview** returns the controls to Studio. When the desktop only supports one window the controls stay beside the text.
4. Choose **Use trial values** to make your adjustments the initial values of editable blocks. This button appears when the trial differs from the text. **Use formula** takes the values written in the text. Either replaces the current recipe in one undo step. Assign your own ID, save the editable JSON and export the package. **Where can I use it?** lists editor menus, selection requirements and any incompatibilities.
5. **Back to draft** keeps your text for **Resume formula** and drops trial adjustments. Resuming after applying also returns to the text. Applying again replaces subsequent block and panel changes. Use **Save formula as…** to keep comments and loops in a new .live file. A workspace, recipe or package does not store the original formula text.

### When a sample looks wrong

**Open formula…** reads a .live file as text. Save unsaved text first or use **Cancel edits** and confirm discarding it. A pause in typing runs the local check. **Check** runs a pending check immediately. An invalid edit clears the previous sample. Read the message below the text and check the quoted line when present. Keep the operation on the first line and a return expression last. See the [formula language](../docs/live.md).

Text changes reset trial controls and the view. A local sample stays loaded across edits with the same operation and reference requirements. Try the generated sample to isolate a media problem. **Retry preview** retries rendering after an error. Applying brings the trial sample into the draft for comparison. Media stays out of exported files.

In **Try panel**, expand **Review changes and hidden controls** to see changed defaults and which switch to adjust first. Clear Find and check the other tabs. **Restore original defaults** resets the whole trial and keeps your style edits. **Save layout** commits the trial to the draft. **Cancel** restores the entry values and layout.

**Open or fork…** and file drop also accept .live files, which open directly as blocks. OBJ files place a native solid at each referenced vertex, up to 31. For edge and surface samples see [mesh import](../docs/mesh.md). GPL and JASC-PAL files create a Grade from up to four colors sampled in file order including both endpoints. For explicit indices use [portable import](../docs/portable.md).

In a visual panel use Command or Control with 1 to design and 2 to try the controls. **Reuse layout…** previews a mapping from another recipe or package. Choose the matches before applying. Layout undo leaves trial values alone. **Dock preview** returns a separate window to the editor.

**Save workspace…** writes a new .craftstudio file. It contains recipe source, applied layout, the selection size estimate and the current panel position. Reopen it with **Open workspace…** or --open. History starts fresh. It carries no local media, file accesses, editor grants or running jobs. Save your recipe and package separately for interchange.

### Arrange a separate preview

Open Chromapath with **Try panel** and choose **Separate preview window**. Under **Sample position**, choose **Above** to keep the image near the top, **Below** for controls first, or **Beside** for two columns. Widen the window until the columns appear. Narrowing it stacks them again without losing your choice. **Hide sample** leaves just the controls in the preview window. The main Studio sample stays available. Formula previews offer the same positions for the current session.

In a panel window, turn on **Edit styles here**. Pick a control, change its group or guidance, then try its widget below. Both inspectors share the selection and style history. Use **Previous control** and **Next control**, or Command/Control with `[` and `]` outside text fields. Navigation wraps and moves focus to the control name. **Restore this style** returns that control to its entry layout while preserving its current value. **Undo style** in Studio can reverse the restore.

Dock or close the preview to continue editing in Studio. **Save workspace…** remembers the sample position while the panel session is open, including when docked. A custom position uses workspace version 2. Choose **Below** for version 1 compatibility. Reopening starts with the window inspector closed. Window preferences stay out of recipes and packages.
