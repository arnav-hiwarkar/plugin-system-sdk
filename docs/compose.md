# Compose one native tool

Save this graph as `joins.json` and substitute an ID you own.

```json
{
  "schema": "craft.compose.1",
  "id": "studio.example.joins",
  "version": [1, 0, 0],
  "title": "Join review",
  "nodes": [
    {"name": "pause", "op": {"Quiet": {
      "enter": 0.01, "leave": 0.02, "window_ms": 10,
      "min_pause_ms": 500, "after_ms": 120, "before_ms": 80
    }}},
    {"name": "label", "op": {"Notes": {"prefix": "Check join"}}}
  ],
  "edges": [{"from": "pause", "port": "Cuts", "to": "label"}],
  "output": "label"
}
```

```sh
craft-ext compose joins.json
craft-ext compose joins.json --output review.json
craft-ext tool pack review.json --output review.craftplugin
craft-ext tool verify review.json review.craftplugin
```

The first command reports the operation, permission, digest and editor routes offline. The second also creates editable Tool JSON and refuses existing paths. After editing, pack and verify the edited JSON. Recompile the graph to a fresh path to try another arrangement. Editors review one native operation and supply all document inputs. Graphs cannot name targets, set permissions or grant access.

## Wiring

Each node has one unique name of 1–48 ASCII letters, digits, underscores or hyphens. Connect all nodes in one path ending at `output`. Edge direction determines order regardless of array order. Use at most six nodes, five edges and 32 KiB of graph JSON. Editable Tool JSON must fit 16 KiB.

| Start operation | Next nodes and ports | Native command |
| --- | --- | --- |
| `{"Tile": …}` | Texture → Cycle | TileMotion in EffectCraft or FilmCraft |
| `{"Quiet": …}` | Cuts → Notes | CutNotes |
| `"Selection"` | Layers → one to four Curves | CurveStack in PhotoCraft only |
| `{"Channels":{"blend":"Subtract","invert":false}}` | Layers → one to four Curves | Develop |
| `{"Mask": …}` | Mask → Repair or Curves, then Layers → further Curves | Finish |

For **Tile → Cycle**, use the `Pattern` settings from a pattern tool as the value of `Tile`. Set `Cycle` to an object with `period` (two pixel sizes, 8–512 each), `frames` (2–1,800) and `travel` (two signed whole tile counts, −8 to 8 each). The tile supplies only its RGBA plane. Height and normal channels are never written. The single compiled operation needs `tool.tile_motion`. An EffectCraft user chooses a solid and gets an editable effect. A FilmCraft user chooses a bin and gets a generated source. Neither route reads a document as the tile or writes a media file.

A single selection curve requires `tool.curve_stack` level 2. Two to four layers still work with level 1. The compiler never converts this path to an unmasked clip adjustment.

Use the inner settings from `craft-ext tool new <kind> --id <owned-id>` for Quiet, Curves, Mask and Repair (kinds `quiet`, `curves`, `matte`, `retouch`). For Mask choose `alpha` or `luminance`, `replace_mask` and `limit_to_selection: true`. Finish allows one optional repair before up to four curves and requires at least one edit. Channels combines two editor-approved channels in host order using Add, Subtract, Intersect or Exclude, then applies inversion. Every subsequent Curves connection uses Layers.

In Rust enable the `author` feature of `craft-plugin-review`. Use `craft_plugin_review::compose::Graph::read(bytes)?.compile()?` or construct the public graph types and call `compile()`. The returned Tool uses the ordinary validation and packaging API.
