# Check a package against a saved editor profile

Use the CLI from the SDK version you want to support. Choose `effectcraft`,
`filmcraft` or `photocraft`. The snapshot lists built-in SDK support for that
editor. It does not inspect an installed editor or check GPU availability.

```sh
craft-ext capabilities --for effectcraft
craft-ext capabilities --for effectcraft --json > effectcraft.json
```

Keep the JSON file with your release checks. With a newer CLI, compare a
package or suite against that snapshot and optionally simulate a lower limit.

```sh
craft-ext compatibility examples/recipes/Aureole.craftplugin --for effectcraft --profile effectcraft.json
craft-ext compatibility examples/recipes/Aureole.craftplugin --for effectcraft --profile effectcraft.json --limit gpu.preview=0 --json
```

The editor must match the profile. Limits can only reduce support. Omit
`--profile` to check current support. A completed report can include refused
entries, so check each entry's `decision`. The JSON report includes the saved
`profile` only when supplied. Neither command installs or enables anything.
