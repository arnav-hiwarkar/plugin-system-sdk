# Review one draft item

A cleanup is a separate tool with a write permission. CleanSlate only reports findings. Its approval cannot authorize any removal.

| Tool | Editor | Eligible candidate |
|---|---|---|
| ClearCue | EffectCraft | One point marker in the active composition with a matching comment |
| ClearCue | FilmCraft | One matching point comment on the active sequence |
| ClearDraft | PhotoCraft | Select one layer to keep. Choose a different unlocked, empty raster above the bottom layer with a matching name. |

The examples use the literal prefix `Draft ·`. Work on a copy. Add two matching candidates and an unrelated item. Review a single eligible candidate, cancel and check that all three remain. Reopen the tool, preview the intended change, confirm it and undo. Try an item with attached content or a protected reference. A prefix alone never authorizes the operation.

Use **remove-marker** or **remove-empty** in Studio's tool designer. The CLI equivalent for a new marker tool is

```sh
craft-ext tool new remove-marker --id org.example.draft-notes
```

Change `command.RemoveMarker.prefix` in the resulting JSON. Use 1–32 printable characters with at least one non-whitespace character. No regular expressions or wildcards are interpreted. Pack and verify a fresh file, then check compatibility with its intended editor. Keep the review specific to the chosen item. Bulk removal requires a different contract.
