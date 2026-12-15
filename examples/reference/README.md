# Built-in reference packages

Each file selects one operation already implemented by its named Craft host.

| Package | Host | Built-in operation |
| --- | --- | --- |
| `Beacon.craftplugin` | EffectCraft | Compose an adjustable lens flare around a manual anchor or a tracked highlight. |
| `Dialogue.craftplugin` | FilmCraft | Propose video angle cuts from two aligned microphones while preserving the master audio. |
| `Portrait.craftplugin` | PhotoCraft | Apply editable tone and detail gains using brush coverage. |

Each package contains a single stored ZIP member named `craft.v1`. Its canonical UTF-8 JSON object has four fields in order: `schema` (`craft.reference.1`), `sdk_pin` (the review crate's exact SDK revision), `operation` (the package name without its extension), and `host` (the lowercase host name from the table). The reader requires the fixed operation and host pairing and exact canonical bytes. The profile selects the operation. The host supplies parameters, source data, and permissions.

Review shows version `1.0.0` and an empty Glow finishes list. A receipt uses the package's lowercase SHA-256 digest, one space, and `craft.reference.1`, with an optional final newline. Import and receipt comparison both leave the package Off.

These fixtures are original Craft reference data, generated from the profile and mappings above using the kit's existing carrier format. They are licensed under MIT OR Apache-2.0.
