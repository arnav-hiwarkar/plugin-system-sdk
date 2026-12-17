# Try a reversible package change

Each example here is version 1.1.0 of one [original tool](../tools). The version belongs to the example. Both releases use the same tool schema. Keep the folders separate so that you can remove either from the local library without moving the project.

1. Open a copy of a project. Review, preview and apply the 1.0.0 tool from the original folder. Save and reopen with that folder unavailable. Look for the native object.
2. Compare the two archives. Check the identity, changed bytes and requested access. Verify the source separately before trusting the author. Comparing files cannot authenticate a publisher.
3. Review the 1.1.0 file in this folder using the appropriate action below. Cancel once and inspect the original. Repeat the review, approve the preview and apply. Undo should restore the original geometry, transition or channels and the prior package record. Redo should restore the update.
4. Save again with both packages unavailable. Check that the native output survives. Reopening should never restore permission to run another review.

| Original file | Where to review the change | What to compare |
|---|---|---|
| SilkHelix | EffectCraft → Inspect Saved Results → Review Surface Upgrade on Layer | Select the original unlocked mesh. Choose Reset to Package Defaults to see the wider ribbon with one and a half turns. The initial proposal preserves your own settings. |
| WindowSweep | FilmCraft → select the saved wipe → Review a newer version… | Keep the existing cut timing. Look for a broader, reversed edge with the opposite slant and compare all three sample frames. |
| MintIslands | PhotoCraft → Filter → Plugins → Plugin Package… → Choose newer Pattern version… | Look for a coarser amber pattern. Check the saved seed, relief and tile dimensions, and review the material channels. |

From the SDK root, repeat with the other two filenames as needed.

```sh
craft-ext compare examples/tools/WindowSweep.craftplugin examples/updates/WindowSweep.craftplugin
craft-ext tool verify examples/updates/WindowSweep.json examples/updates/WindowSweep.craftplugin
```

For a refusal case, offer the 1.0.0 file to the updated instance as an upgrade. To check a conflict, change the original native output before starting the update. A replacement should require a new review or a separate object. Keep the original edit intact.
