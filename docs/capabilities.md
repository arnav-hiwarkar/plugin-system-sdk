# Decide whether a plugin fits an editor

Start with the smallest relevant package. A saved editor profile describes a reader and its registered operations. A profile cannot install a handler, authorize files, reserve memory or promise a GPU.

## Make a project check without editor code

In Studio's **Tool designer**, choose **inspect · CleanSlate**. Give it a new ID under your own namespace, choose which names and switches to flag and set a size target. A zero target skips that check. Save the pair into an empty folder. The equivalent CLI path begins with

```sh
craft-ext tool new inspect --id org.example.delivery-check
```

Edit the generated source. For a 1080p delivery set `command.Inspect.max_pixels` to `2073600`. Enable `locked` to list locked items. Keep at least one rule active. Then run

```sh
craft-ext tool pack org.example.delivery-check.json
craft-ext tool verify org.example.delivery-check.json org.example.delivery-check.craftplugin
craft-ext compatibility org.example.delivery-check.craftplugin --for filmcraft
craft-ext compatibility org.example.delivery-check.craftplugin --for photocraft --limit tool.inspect=0
```

Expect an available route in the first report and a refusal in the second. In an editor with the handler, choose the matching command and review access. For a useful first example, use a 4K canvas with two items named “Title” and one hidden item. The report identifies the large canvas and both duplicate names. The hidden item also has a visibility warning. The original document, source pixels, filenames, history and render settings remain outside the tool's write scope.

| Editor | Entry point | Inspection scope |
|---|---|---|
| EffectCraft | Effect → Plugin Package… | Layers of the active composition |
| FilmCraft | Clip → Inspect Sequence… | Video and audio tracks of the active sequence |
| PhotoCraft | Filter → Plugins → Plugin Package… | Layers of the active document |

The host constructs a temporary list of labels, visibility and lock states. The rules compare trimmed names using Unicode lowercase, with no normalization of combining marks. Review is capped at 4,096 items and 4 MiB of labels. The report holds local indices and issue types. It has no patch, write action or external destination.

## Keep version numbers independent

| Field | Contract |
|---|---|
| Package ID and three-part release | Identify an author's build. Change the release when repacking different content. Verify the digest independently. |
| Container and reader | A single entry uses the reader for its schema. A suite additionally requires `package.suite`. Unsupported framing or an unrecognized operation stops parsing. |
| Recipe API | The major must match and the declared minor must fit the reader. Earlier declarations keep their existing semantics. |
| Named capabilities | The reader projects required minima from the validated operation. A missing required key in a supplied profile is unavailable. Current support and explicit limits are both ceilings. |
| Editing state | The native host owns this schema separately. Surface, WindowSweep, VoiceLift and MintIslands support specific versioned editing records. See [recovery](recovery.md). |

[Export a profile](host-profiles.md) and [simulate it in Studio](studio-compatibility.md). A compatible entry can still require a different selection, color profile, target or memory budget. If `gpu.preview` is absent for an optical recipe, compare with the CPU route. Missing `image.optics` refuses that recipe. Nothing in a report grants access. The checks apply independently to valid members of a well-formed suite. An invalid declaration, duplicate ID or corrupt member rejects the container at import.

## Add a genuinely new operation

1. Prefer changing an existing recipe, graph or tool if its permissions and output already fit. See [template forking](studio-template.md), [masked finishing](finish-builder.md) and [typed tools](tool-authoring.md).
2. For a new primitive, implement a bounded typed algorithm, validate all settings, define coordinate and color conventions, and include a cancellation path. Keep object handles, path selection and publication in the host.
3. Add a validated `Command` variant in the review crate. Give it a stable capability key, work category and supported hosts in `register_tools!` in `contract.rs`. Add any secondary requirements derived from settings. Declare the exact permission, route, selection and refusal reason in `tool.rs`. Keep all hosts without an adapter off that list.
4. Add an editable source, a matching archive, a starter in the CLI's tool registry and Studio controls. Inspect the custom-ID version against a current profile, a missing handler and a missing optional feature.
5. Implement the native handler only in the target editors. Check the request identity, permission, stale target and resource limits before preview and adoption. Add a cancellation case, failure and recovery cases, and a project round trip for edits. Keep read-only reports out of undo history.

An entirely new primitive needs a new SDK and the corresponding editor build. An author can change data, controls and supported combinations within existing contracts independently. A package cannot insert executable code, invent new permissions or override the registry.

### Register saved editing independently

If an operation persists an optional editing record, register its command
pattern, editor, stable `state.*` key and exact schema in
[the editing registry](../crates/craft-plugin-review/src/contract/editing.rs).
Place a specific shape before a catch-all pattern. The registry feeds the
descriptor, exported profiles, CLI and Studio. A change to the record schema
alone leaves the operation minimum and package bytes unchanged. Preserve
unknown records and native output in the project reader. Require a separate
review for migration and ensure Undo restores both the old record and result.
Check an older snapshot, a missing reader and an unknown future schema with
[the offline profile workflow](host-profiles.md).
