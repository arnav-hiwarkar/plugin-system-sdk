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

## Can a recipient change a saved result?

Check both the entry decision and the optional `editing` object. For example,
simulate an older editor that can create a transition and only knows how to
edit a version 1 transition record.

```sh
craft-ext compatibility examples/tools/WindowSweep.craftplugin --for filmcraft --limit state.wipe=1 --json
```

Expect `decision: compatible` and `editing.decision: incompatible`. The package
uses `tool.wipe` v1. A new edit writes a v2 record with the sequence frame rate
and duration. Native playback has its own checks.

| Saved editing decision | What to do |
|---|---|
| `supported` | Check the exact package and unchanged target in the editor before a fresh preview. |
| `unreported` | The snapshot lacks this reader. Ask for a profile from the matching SDK. |
| `incompatible` | Keep the native result. Choose a reader for this exact record schema before re-editing. |
| `package_refused` | Resolve the entry refusal before attempting a package edit. |

An absent `editing` field means this entry has no package-specific record for
that editor. The report checks records written by the current SDK. It cannot
inspect a particular project's data, infer migration support or grant access.
A newer unknown reader stays unconfirmed even when a simulation limit is set.
