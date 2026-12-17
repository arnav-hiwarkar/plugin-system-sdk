# Craft plugin SDK

[Plugin project](https://github.com/arnav-hiwarkar/plugin-system) · [EffectCraft](https://github.com/arnav-hiwarkar/plugin-system-effectcraft) · [FilmCraft](https://github.com/arnav-hiwarkar/plugin-system-filmcraft) · [PhotoCraft](https://github.com/arnav-hiwarkar/plugin-system-photocraft)

This independent development repository builds on [Storytold’s craft-extensions](https://github.com/storytold/craft-extensions). The default branch is `plugin-system`. Use an editor build from the linked repositories to try the packages.

## Native SDK development snapshot

Use the [matched revisions](https://github.com/arnav-hiwarkar/plugin-system/blob/integration/native-1217/docs/native-run/ledger.md) of the SDK and the three editors together. This is a source snapshot. Compilation, interactive behavior, output parity and performance still need verification.

**For artists**, open the [four starter suites](examples/suites/README.md) as a folder in the local library. Select one entry, read its required selection and access, and begin a review with access off. A separate copy of the same member alongside its suite can make exact recovery ambiguous. Keep the editable [showcase](docs/showcase.md) in a different folder.

| Goal | Where to start |
|---|---|
| Build a package with your own ID | [Fork a panel](docs/fork-a-panel.md), [bind controls in Studio](docs/studio-template.md) and [share reviewed settings](docs/panel-preferences.md) |
| Combine existing operations into one native edit | [Compile an operation graph](docs/compose.md), [edit the result and recover its steps](docs/studio-compose.md) or [build a masked finish](docs/finish-builder.md) |
| Check a recipient or update | [Check each suite member](docs/host-profiles.md), [compare builds](docs/compare.md) and [stage a reversible local copy](docs/studio-copies.md) |
| Implement another editor handler | [Register a capability](docs/capabilities.md) and [bind it to a document lifetime](docs/host-lifecycle.md) |
| Recover a project | [Open with access off](docs/safe-start.md), [locate saved results](docs/recovery.md) and [resolve preview failures](docs/preview-limits.md) |

The native path accepts data for supported editor operations. New operations need an SDK implementation and a corresponding editor handler. The older receipt and store experiments below are separate from these workflows.

## Make a local plugin

Open [Craft Plugin Studio](studio/README.md) for the desktop authoring path or use the
[CLI and Rust SDK](docs/plugin-author-path.md). Both paths produce a single data-only
`.craftplugin` file. Editable examples are in [examples/recipes](examples/recipes).
Grade targets all three editors. Beacon drives a light in EffectCraft, Dialogue plans
picture cuts in FilmCraft, and Portrait and Mend edit selections in PhotoCraft.
Every editor import starts Off. These interfaces are in development. For an offline
inventory of the examples, run `craft-ext audit examples/recipes`. See
[checking a folder](docs/plugin-author-path.md#check-a-folder-before-sharing) for the
machine-readable report and per-editor checks.

## Earlier Glow receipt experiment

You can now create, test and export one fixed [Glow recipe](crates/craft-plugin/tests/fixtures/dependent/src/lib.rs).
It declares one strength control and three operations on the current image. The CLI recognizes that
recipe without executing author code. Only whitespace and ordinary comments can change in this preview.

From the kit root on macOS or Linux, with dependencies cached and the default Cargo target directory,
run this in a shell. The temporary folder keeps your project and exported package together.

```sh
(
  set -e
  cargo build --offline --locked --release -p craft-ext
  cli="$PWD/target/release/craft-ext"
  demo=$(mktemp -d)
  cd "$demo"
  project=$("$cli" new glow --id org.example.glow)
  cd "$project"
  "$cli" build
  "$cli" test --expect glow-a > "$demo/test-receipt.txt"
  cat "$demo/test-receipt.txt"
  package=$("$cli" pack)
  echo "$package"
  "$cli" inspect "$package"
)
```

Keep the test line. Its first field is the SHA-256 of the entire package. The second identifies the
control schema. Test verifies the frozen recipe and checks twelve complete CPU outputs against
[independently derived expectations](crates/craft-ext/tests/it/golden.rs). Pack replays the frozen
Build input, so later source edits require another Build and Test. A replaced candidate fails verification.
The local project state assumes a trusted working directory. The receipt is unsigned.

**Stop at UNBOUND.** Inspect reports metadata. Its editor instructions describe a future step.
No editor currently opens this package through this path. Leave it out of the store.

The [SDK](crates/craft-plugin/src/lib.rs) also has a separate Rust consumer test. The
[plugin lab](crates/craft-plugin-lab/README.md) exercises nine standalone workflows, including
[reusable brush presets](crates/craft-brush-pack/README.md). Try [the Wasmtime tile](experiments/tile/README.md)
separately for custom code. The [session review API](crates/craft-plugin-review/src/lib.rs)
has no runtime or installer. It owns the retained bytes and receipt comparison in each editor.

```sh
cargo test --offline --locked -p craft-plugin -p craft-ext-core -p craft-ext
cargo run --offline --locked --release -p craft-plugin-lab --example demo
```

## Separate extensions and store design

One place to find, install and switch **themes, plug-ins and resources** for the Craft App Suite,
shared by every app and reachable from each of them. The browser itself is native to ArtCraft Launcher;
this repository holds the shared contract and the on-disk store the launcher and the apps both use.

**Status: provisional and early.** No app or launcher ships it yet. The API will change.

The architecture for the full plugin and add-on system has been reviewed and its six open decisions are
settled: [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md), with its [decision record](docs/DESIGN-DECISIONS.md),
the [topic proposals](docs/TOPIC-PROPOSALS.md) behind it and a [gap analysis](docs/ARCHITECTURE-GAP-ANALYSIS.md)
whose maintainer answers the direction below and [`docs/THREAT-MODEL.md`](docs/THREAT-MODEL.md) now follow.

## Direction

- **Internal first, open store next.** Release builds install extensions built by the Craft organisation,
  plus files a person adds themselves. The open community store is the accepted target: it opens when the
  catalogue client lands, with the review gates in [`docs/THREAT-MODEL.md`](docs/THREAT-MODEL.md) and an
  outside security review before public launch.
- **Native plug-ins are accepted, labelled and consented.** The design lists native plug-ins, out of
  process, labelled "Native: full access to your computer", with explicit consent and two-maintainer review
  of every native listing and release. Nothing native is built here yet.
- **The store builds and hosts nothing.** Assets download from the author's GitHub Releases, with a public
  source link and a pinned digest.
- **Install once, enable per app.** Apps read the shared store; a running app notices an install without a
  restart. An app with no launcher can still install from a file.
- **Ranking without telemetry.** The store ranks by GitHub stars fetched centrally, no download telemetry.
  Pilots run in order EffectCraft, FigCraft, PhotoCraft.

## Crates

| Crate | What it is | Builds for wasm |
|---|---|---|
| `craft-ext-core` | Package manifest, ids, paths, trust tiers, the theme palette and contrast check, the catalogue index schema. Pure data and validation. 63 tests; 27 deliberate breakages each caught (`docs/mutation_check.py core`). | yes |
| `craft-ext-store` | The shared store on disk: bounded unpacking, atomic installs, enable per app, the read side apps use. Never touches the network. 48 tests; 34 deliberate breakages, 31 caught and 3 equivalent with stated reasons (`docs/mutation_check.py store`). | no |

## Rules this code follows

- Everything read from a package, an index or the network is hostile input. Sizes are capped before
  parsing, ids and paths are checked by character class, archives are unpacked with count, size and ratio
  limits and no path may leave its folder.
- Non-test code never panics (`unwrap`, `expect`, `panic!` are denied in every crate root). No `unsafe`.
- A package never states its own trust level; the host assigns it from where the package came from.
- Themes carry no code. The code on `main` gives plug-ins no files, network or clock and requires the
  permissions list to be empty; the accepted design replaces that with permission families — declared in
  the manifest, granted by the person in the host, checked on every call — once the operations kit lands.

## What is not done

Signatures, the signed expiring catalogue, the revocation list wired to a running launcher, the permission
families, the native plug-in host, the sandbox runtime host, the catalogue client and the manager interface
are not built, nor are fuzzing and the outside security review. Nothing has been run against a live server,
on macOS or Linux, or with a real OS-level file lock under heavy contention. The state-file rollback after
a failed save is written but not exercised by a test.

## Develop

```sh
cargo fmt --all --check
cargo clippy -p craft-ext-core --all-targets -- -D warnings
cargo test -p craft-ext-core
cargo test -p craft-ext-store
python docs/mutation_check.py core   # or store; run alone, it edits sources
cargo check -p craft-ext-core --target wasm32-unknown-unknown
```

Run one crate at a time. Licensed under MIT OR Apache-2.0.
