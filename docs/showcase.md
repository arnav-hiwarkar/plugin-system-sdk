# Craft Showcase

Thirty original starting points for the local plugin-enabled builds. Each folder has ten importable packages, their editable sources and an artist guide. Eleven Grade packages also work across all three editors.

## Try a package

1. Choose a recipe below and make the selection in its guide. Start with a copy of your project.
2. Import the `.craftplugin` file in the editor. It starts Off. Check the ID, requested access and target, then enable it for that target.
3. Adjust the controls and preview. Cancel discards the proposal. Apply writes one native undo step. If the target changes, review it again.

| Editor | Start here | Menu |
| --- | --- | --- |
| EffectCraft | HoneyAnamorph on bright lights, CurtainCall on short text | Effect → Plugin Package… |
| FilmCraft | TideAndBrass on a shot, SteadyInterior on uneven lighting | Clip → Color Grade Plugin… for Grade and Pulse, Clip → Multi-Camera → Dialogue… for microphone workflows |
| PhotoCraft | WindowDodge on a dark subject, BackdropPatch on a scuffed background | Filter → Plugins → Plugin Package… |

## Make it yours

Open a matching JSON file in Craft Plugin Studio, or choose **Templates… → Browse and preview… → Showcase** and select an editor. Clear Showcase to find all compatible recipes, including Grades featured under another editor. Give your copy its own package ID before exporting a new pair. Keep the original files together.

With the updated local tools on your path, run these in an empty directory. Replace the example ID with one you control.

```sh
craft-ext templates --showcase --for effectcraft
craft-ext create HoneyAnamorph --id org.example.daybreak --for effectcraft
craft-ext audit . --for effectcraft
```

Studio uses generated images, layer diagrams, 3D poses, brightness readings and microphone levels. These samples demonstrate default settings. Check actual artwork, edit timing and exported color in the destination app.

## EffectCraft

Select visible, unlocked artwork and open **Effect → Plugin Package…**. Choose the packed file in [examples/recipes](../examples/recipes/), review the requested changes and enable it for preview. Each pair starts Off. Edit the matching JSON in Studio to change the design. Keep your original pair when saving a variation.

For animation, give the selection at least two frames. Try a one- or two-second span so you can see the timing. For Motion, the first selection sets the duration. Use clean 2D layers with no existing transform animation.

### Light and surface

Use a single non-adjustment layer in a supported built-in working space, up to 9,437,184 pixels. Judge fine detail at full resolution. All three preserve existing alpha.

- [HoneyAnamorph](../examples/recipes/HoneyAnamorph.craftplugin) · [source](../examples/recipes/HoneyAnamorph.json) · Grade. Start with streetlights or sun on water. Sweep **Warm share** from left to right to trade a tight blue glint for a wide amber ellipse. Lower Highlight gate on dim footage. The two passes run in sequence, so the first can brighten the second.
- [CabinetSignal](../examples/recipes/CabinetSignal.craftplugin) · [source](../examples/recipes/CabinetSignal.json) · Grade. Try pixel art or a score panel. Raise **Line depth** to cut dark rows into sharpened graphics. Compensation adds phosphor glow as the screen gets darker. The four-pixel pitch can alias in a reduced preview.
- [MetroInk](../examples/recipes/MetroInk.craftplugin) · [source](../examples/recipes/MetroInk.json) · Grade. Choose a skyline or an object against a contrasting wall. Raise **Reject detail** until the large outlines stand clear of texture. Lines shift from red to gold to mint across a darkened image. This follows luminance edges, so a flat alpha silhouette alone may give little detail.

### Moving light

- [TokenRush](../examples/recipes/TokenRush.craftplugin) · [source](../examples/recipes/TokenRush.json) · Drift. Put it on an opaque dark game backdrop. Move **Pickup** to the reward beat. Gold flecks swell, flash and retrace part of their flight. The seeded flow wraps across the layer and cannot seek a target or collide with shapes.
- [Switchback](../examples/recipes/Switchback.craftplugin) · [source](../examples/recipes/Switchback.json) · Beacon. Choose a dark title card. Set **Hairpin** to the cut point. An icy streak travels right, opens into a ring, changes lanes and returns in red. This is one moving flare with a horizontal streak. It leaves no persistent trail.

### Type, icons and keys

- [CurtainCall](../examples/recipes/CurtainCall.craftplugin) · [source](../examples/recipes/CurtainCall.json) · Motion. Choose one short text layer and select words as the unit. Try **Bow** to let later words hang lower before they rise into line. Hold delays the fade while the slide begins. Use up to twelve words or non-space characters. A single unit has no rank variation.
- [DockSnap](../examples/recipes/DockSnap.craftplugin) · [source](../examples/recipes/DockSnap.json) · Motion. Select up to twelve badges or menu items. Place each pivot at its farthest rightward excursion. Move **Impact** to time the first hit. Items slide from the left, pull back and settle slightly left of that pivot. Progress is bounded, so the default landing inset is 8% of the 0.32 travel distance. Set Landing inset to zero for an exact pivot landing without overshoot.
- [BreathKeys](../examples/recipes/BreathKeys.craftplugin) · [source](../examples/recipes/BreathKeys.json) · Timing. Select five or more ordered transform keys. Move **Changeover** to shift the strongest incoming ease toward an earlier or later key. Release bias gives the departures a complementary rhythm. This sets zero-speed influences without moving keys. Use at most 128 keys and avoid roving keys or expressions.

### Depth and contact

- [InfinityMarquee](../examples/recipes/InfinityMarquee.craftplugin) · [source](../examples/recipes/InfinityMarquee.json) · Formation. Select an anchor layer in an Advanced 3D composition. Try **Laps** at −1 to reverse a necklace of 32 spheres around a figure eight. The larger amber branch and smaller indigo branch cross at different depths. The spacing assumes 32 spheres. If you change the count, set spacing to (count − 1) / count to keep the seam even.
- [CharmToss](../examples/recipes/CharmToss.craftplugin) · [source](../examples/recipes/CharmToss.json) · Motion with planar simulation. Place four small badges in a loose diagonal just left of center, then select them in chain order. Try **Stay visible** at one to study the landing. The free chain launches right, curves back under gravity, bounces and fades tail first. Use up to twelve unparented layers with unkeyed pivots. Allow clearance above the floor at 0.39 short sides below center. Contacts use discs of radius 0.038 short sides regardless of artwork shape.

## FilmCraft

Each pair in [examples/recipes](../examples/recipes/) contains a JSON source for Studio and an Off package for FilmCraft. Pick the package at the menu below, review permissions and preview before applying. Keep the original pair together. Give a derivative its own ID before packing.

### Grade · Clip → Color Grade Plugin…

Select a Rec.709 clip at the playhead for the first three. The last two use optical passes on an online local movie or still in Rec.709 or Rec.2020. Judge glow and sharpening at full resolution.

| Recipe | Try first | What to watch |
|---|---|---|
| [TideAndBrass](../examples/recipes/TideAndBrass.craftplugin) · [source](../examples/recipes/TideAndBrass.json) | On a harbor sunset, move **Crossover** until a face looks neutral. | Lower midtones take on teal and upper midtones turn brass. Black and white stay anchored. The bands follow brightness across the entire picture. |
| [SilverRetain](../examples/recipes/SilverRetain.craftplugin) · [source](../examples/recipes/SilverRetain.json) | On street footage, raise **Silver** to blend in a dense monochrome print. | Shadows deepen and light surfaces brighten. Raise Highlight color to keep bright signage colorful. This bleach bypass look adds no grain. |
| [GreenSpill](../examples/recipes/GreenSpill.craftplugin) · [source](../examples/recipes/GreenSpill.json) | On green bounce from a backdrop, raise **Cleanup** until the fringe recedes. | Excess green falls while red and blue return. Check foliage and wardrobe too. This affects every green object and creates no matte. |
| [TailLight](../examples/recipes/TailLight.craftplugin) · [source](../examples/recipes/TailLight.json) | On a wet night street, raise **Halation** around headlights. | A tight amber bloom feeds a wider red halo around hot cores. Lower Lamp threshold for dim sources. Bright skies can glow too. |
| [VeilAndThread](../examples/recipes/VeilAndThread.craftplugin) · [source](../examples/recipes/VeilAndThread.json) | On a backlit close-up, set **Veil** for a soft highlight wash. | Thread adds fine edge contrast after diffusion. Check hair and noisy shadows before increasing it. |

### Pulse · Clip → Color Grade Plugin…

Select a short Rec.709 clip of 3–360 frames at the playhead. Check the proposed native keys, especially around flashes and detected cuts.

| Recipe | Try first | What to watch |
|---|---|---|
| [SteadyInterior](../examples/recipes/SteadyInterior.craftplugin) · [source](../examples/recipes/SteadyInterior.json) | On a locked shot under pulsing lights, adjust **Motion limit**. | Higher values allow correction during larger changes in average color. The first and last frames of each shot stay untouched. Dark areas reduce upward correction. Subject movement can fool the meter. |
| [CutCadence](../examples/recipes/CutCadence.craftplugin) · [source](../examples/recipes/CutCadence.json) | On a short dance montage, set **Accents** to the number of hits per shot. | Contrast and saturation pulse together and restart at detected cuts. Short shots can miss peaks. This uses shot duration alone and neither listens to audio nor makes cuts. |
| [WindowSeat](../examples/recipes/WindowSeat.craftplugin) · [source](../examples/recipes/WindowSeat.json) | On a train interior, lower **Range trigger** until passing windows activate the grade. | Highlights ease down and shadows lift when bright and dark regions coexist. Coarse cell averages can miss tiny lights. Check for pumping as windows leave frame. |

### Dialogue · Clip → Multi-Camera → Dialogue…

Use a normal-speed two-camera clip with synchronized embedded microphones in a 48 kHz sequence. Start on the host. Review both microphone permissions. The detector samples levels every 100 ms and cannot identify speakers by voice.

| Recipe | Try first | What to watch |
|---|---|---|
| [PodcastPace](../examples/recipes/PodcastPace.craftplugin) · [source](../examples/recipes/PodcastPace.json) | On an interview with mic bleed, raise **Clear lead** until interruptions stop stealing the frame. | Votes require a level gap and sustained speech. Guest votes taper at both ends. These are preferences, so a loud guest can still win. |
| [PresenterBed](../examples/recipes/PresenterBed.craftplugin) · [source](../examples/recipes/PresenterBed.json) | Also select an overlapping music clip with static Volume. Set **Guest ducking** to zero for presenter-only dips. | Strong narration makes deeper dips with slower returns. Guest vote controls camera bias independently. Authorize Volume separately and review audio ducking keys. The envelope returns to original volume at both ends and cannot analyze the music. |

## PhotoCraft

Select pixels on a visible, unlocked RGB8 raster layer unless a row gives other instructions. Open **Filter → Plugins → Plugin Package…**, import the matching `.craftplugin` from **recipes**, review its requests and enable it. Preview before applying. Keep the matching JSON for editing in Studio. Export a fresh pair after changes. All packages start Off.

### Portrait

| Recipe and target | Try first | What to watch |
| --- | --- | --- |
| [CheekWeave](../examples/recipes/CheekWeave.craftplugin) · [source](../examples/recipes/CheekWeave.json) · Select mottled cheeks or forehead. | Raise **Color cleanup** to smooth warm color flecks while retaining pore brightness. Add a little Pore softness for makeup. | Warmth is a red-over-blue test. Mask lips, hair and warm backgrounds separately. |
| [PaperBite](../examples/recipes/PaperBite.craftplugin) · [source](../examples/recipes/PaperBite.json) · Use a finished print crop at output size. | Increase **Bite** at 100% view. Dark contours deepen more than light edges brighten. | Noise floor skips weak texture. Lower Halo cap around text and high-contrast edges. |
| [BracketBridge](../examples/recipes/BracketBridge.craftplugin) · [source](../examples/recipes/BracketBridge.json) · Select the middle exposure. Approve two distinct aligned RGB8 reference layers, bright first and dark second. | Raise **Open shade** for detail in dark areas. Save lights brings the darker layer into highlights. | The base layer controls both fades. Align first and avoid moving subjects to prevent ghosts. |
| [WindowDodge](../examples/recipes/WindowDodge.craftplugin) · [source](../examples/recipes/WindowDodge.json) · Select a portrait or still life with a dim subject. | Drag **Pool** on the preview to place an oval lift. Move Light below zero to darken instead. | Blacks and whites stay anchored. The oval follows selection proportions, so adjust Stretch after cropping. |
| [PinpointClean](../examples/recipes/PinpointClean.craftplugin) · [source](../examples/recipes/PinpointClean.json) · Inspect a scan with isolated white or colored specks. | Lower **Outlier threshold** to bring stray channels inside the range of their four neighbors. | Tiny stars can disappear. Use BackdropPatch for clusters and scratches. |
| [LinenScreen](../examples/recipes/LinenScreen.craftplugin) · [source](../examples/recipes/LinenScreen.json) · Select a graphic silhouette or bold photo. | Reduce **Threads** until you can see the diagonal ink lines. Cross ink weaves a second direction into shadows. | Fine lines can alias when resized. Set final dimensions first and check at 100%. |

### Grade

| Recipe and target | Try first | What to watch |
| --- | --- | --- |
| [SeaGlassKey](../examples/recipes/SeaGlassKey.craftplugin) · [source](../examples/recipes/SeaGlassKey.json) · Select a coast or turquoise product. | Raise **Cyan floor** to narrow the color retained against a muted background. Turn on Shift water to reveal Toward green. | Both green and blue must exceed red. Pure blue water may drop out. |
| [CarbonRose](../examples/recipes/CarbonRose.craftplugin) · [source](../examples/recipes/CarbonRose.json) · Try a monochrome editorial portrait. | Move **Middle gray** right for deeper carbon shadows or left for more rose paper. Midtone paper sets the ink balance at that point. | Ink mix at maximum removes source hue. The two endpoints determine available contrast. |
| [StarPorcelain](../examples/recipes/StarPorcelain.craftplugin) · [source](../examples/recipes/StarPorcelain.json) · Select glass, jewelry or glazed ceramics with small bright reflections. | Raise **Glints** to spread a warm four-sided aperture around highlights after fine sharpening. Lower Cutoff for softer reflections. | Broad whites also glow. Use supported sRGB or Display P3 rasters, supported tagged RGB16 or embedded linear-sRGB float. Higher depths use CPU and allow up to 2,097,152 pixels and 128 tiles. |

### Mend

[BackdropPatch](../examples/recipes/BackdropPatch.craftplugin) · [source](../examples/recipes/BackdropPatch.json) · On an unmasked RGB8 root layer at normal opacity, select a mark and clean opaque surroundings. Preview, paint with **pin-hole** or **scuff**, then preview again. Raise **Cast removal** to neutralize weak donor tints on a gray sweep. Reduce it on colored cloth. Patch light adjusts midtones in the repair layer. Keep strokes narrow enough for clean donors in two directions within 24 pixels. Selection gaps and transparency stop the search.
