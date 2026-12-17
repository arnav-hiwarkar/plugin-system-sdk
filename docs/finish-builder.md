# Build a masked finish in Studio

In **Tool designer**, choose **finish · SoftProof**. Give the tool a title and replace `org.example.finish` with your own package ID. Soft Proof starts with a highlight mask, a tone and texture correction and a contrast curve. **Reset all steps to Soft Proof** restores these settings while keeping the title, ID and version.

## Try a different look

1. Choose **Replace matte from JSON…** and open `examples/tools/BrightPlate.json`. Lower the bottom of the range to include more midtones. Choose Alpha and turn off the tonal range to follow opacity instead. Finish always intersects coverage with the selection. Only luminance or alpha recipes using Replace mask work here. Each output gets its own new mask.
2. Choose **Use retouch settings from JSON…** and open `examples/tools/ToneSplit.json`. Adjust smoothing and texture or turn the correction off. The matte supplies coverage in place of painted strokes.
3. Choose **Replace all Curves from JSON…** and open `examples/tools/SplitPrint.json`. Append `examples/tools/WarmPrint.json` to put its adjustment on top. Open a channel, split an interval and raise Out to brighten that level. Move layers earlier or later to change the processing order. A straight line from (0, 0) to (255, 255) leaves a channel unchanged.
4. Review the bottom-to-top list and choose **Save JSON and .craftplugin…** in a folder without either output name. Reopen the JSON to revise it. Increase the version and save in a fresh folder. Saving grants no editor access.

Imports copy settings from a single validated tool source of at most 16 KiB. They keep no links to source files. An incompatible import or an append past four Curves leaves the stack unchanged. The builder keeps one to four Curves. Existing retouch-only Finish tools also open unchanged. Add a curve before disabling their only output. Use **Open tool JSON…** to load an entire Finish including its package details.

## Review in PhotoCraft

Use a still RGB document with proof colors and gamut warnings off. Select visible pixels on a visible, unlocked, unlinked top-level 8-bit sRGB raster. Use Normal, full opacity and fill, all channels and default blending. Remove clipping relationships, masks and styles or choose another layer. The canvas must fit within 8192 pixels per side and 16,777,216 pixels total. Including the new layers, PhotoCraft allows up to 512 layers and a layer count times canvas area of at most 268,435,456.

Open **Filter → Plugins → Plugin Package…** and review access. Finish reads selection coverage and selected source pixels. PhotoCraft previews the composite. If the mask covers no visible pixels, widen the range or try Alpha. Review the correction first, then each Curves layer. Applying creates clipped layers with independently editable masks above the source in one undoable edit. The source pixels and selection stay unchanged.
