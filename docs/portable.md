# Turn swatches into an editable grade

Use a local RGB palette to map shadows, midtones and highlights to your own colors. The result is an ordinary Grade recipe for EffectCraft layers, FilmCraft clips and PhotoCraft selections. Each chosen stop gets its own color control. You can change a color after import without touching the original palette.

From the kit root, substitute IDs you own and use fresh output names.

```text
craft-ext portable examples/portable/Embers.gpl --id studio.example.embers
craft-ext portable examples/portable/Tide.pal --id studio.example.tide --pick 1,3,4,6 --mode nearest
craft-ext gradient studio.example.tide.json
craft-ext pack studio.example.embers.json --for effectcraft
```

The first two commands write editable JSON in the current directory. Existing files are protected. The third extracts a reusable gradient for editing stop positions or applying to another source. The last checks one destination and packs the first recipe. Import and enable the package separately in each editor.

## Choose a mapping

- Omit `--pick` to use every swatch in file order for a palette of two to four colors. For a larger palette, choose two to four entries by number, starting at 1. Only RGB rows count. `--pick 6,3,1` reverses the tonal direction of Tide. Repeating an index creates independent controls.
- Stops are equally spaced along weighted source brightness (0.2126 R + 0.7152 G + 0.0722 B). Channels are divided by 255. No profile conversion, palette sorting or nearest-RGB matching occurs.
- `--mode smooth` eases between stops and is the default. Use `linear` for straight ramps or `nearest` for hard bands at stop midpoints. The host's working space and grade settings can affect the final result.
- Valid swatch names get a position prefix. Missing names and labels outside the editor's 32-character limit or character set become numbered Color controls.

## Accepted text formats

Use a regular UTF-8 file with LF or CRLF lines and an optional leading BOM. Limits are 64 KiB, 1024 bytes per line and 2–256 RGB rows. Each channel is an unsigned decimal integer from 0 through 255. Every row must validate, including skipped colors.

| Extension | Accepted subset |
| --- | --- |
| .gpl | GIMP Palette header. Optional Name and Columns fields before the colors, each at most once. Columns accepts 0–256. Blank lines and # comment lines are ignored. Each RGB triple may have a trailing name. |
| .pal | JASC-PAL text version 0100. The third line declares the exact row count. Each subsequent line has only three channels. |

Binary palettes, ASE, alpha and additional color models are outside these formats. For a 3D look use `craft-ext from-cube`. WASM modules and JSX scripts cannot be loaded, inspected as scripts or migrated. Export the swatches separately as text. Only the selected colors and their control labels go into the generated gradient. Editors never need the palette file.

## Author API

With the author feature, classify the extension with `PaletteFormat::from_extension`, bound the read to `Palette::MAX_BYTES`, then call `Palette::read(format, bytes)`. Use `palette.draft(id, &[1, 3, 4], Interpolation::Smooth)` for a Grade source or `palette.gradient` for a reusable gradient. An empty index slice selects the entire palette within the four-control limit.

## Example provenance

[Embers](../examples/portable/Embers.gpl) and [Tide](../examples/portable/Tide.pal) are original kit examples, version 1, written directly as RGB triples for this importer under the kit's MIT OR Apache-2.0 license. The same files supply the package and editing tests.
