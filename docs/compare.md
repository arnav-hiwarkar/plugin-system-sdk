# Compare a proposed update

From the SDK root, assemble two local releases in fresh files. This example keeps the guest card and replaces the lighting tool with an audio chain.

```sh
craft-ext suite pack org.example.show Show show-1.craftplugin examples/cards/GuestCard.craftplugin examples/tools/StudioRim.craftplugin --version 1.0.0
craft-ext suite pack org.example.show Show show-2.craftplugin examples/tools/VoiceLift.craftplugin examples/cards/GuestCard.craftplugin --version 2.0.0
craft-ext compare show-1.craftplugin show-2.craftplugin
craft-ext compare show-1.craftplugin show-2.craftplugin --json
```

The card should be unchanged despite moving. The removed lighting tool loses its EffectCraft route. Check the added Voice Lift entry for its audio access, FilmCraft saved data schema and required capabilities. If the lighting tool was meant to stay, restore it before distributing the suite.

For individual builds, pass the previous file first and the candidate second. Two singles compare directly, with a warning if their IDs differ. With a suite on either side, entries match by ID. A renamed ID appears as a removal and an addition. The digest covers package bytes, so even a version-preserving edit is visible.

The JSON report uses `craft.update.1`. Each entry has prior and candidate descriptors where present. Inspect `new_required` for added or raised minimum levels and `regressions` for lost support or new fallbacks against the SDK's built-in editor profiles. A changed saved schema calls for a reopen check on a copy of a real project. The report cannot prove migration works.

Comparison reads two bounded files. A successful command means both inputs were readable and validated. It neither verifies authorship nor installs, enables or grants access. Review each candidate entry separately before use.

Check `saved_reader_changed` and `surface_kind_changed` as well as the schema
number. VoiceLift and RoomTone use different editing paths even when both
records say version 1. Wave sheets and twisted ribbons share a record reader
but cannot replace one another through a Surface update. A comparison describes
both sides. The editor still validates the actual saved object before editing.
