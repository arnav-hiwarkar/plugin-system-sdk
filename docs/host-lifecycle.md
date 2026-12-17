# Bind a plugin to one editor document

An editor owns the document, the source selection, the active review and the commit. A worker produces a private proposal. A saved project owns the accepted native result. It cannot authorize a future request.

## Choose the boundary

| Family | Capture under explicit consent | Stage privately | Final SDK check |
|---|---|---|---|
| [Recipe](../crates/craft-plugin-review/src/invocation.rs) | An offer and a target through `enable` or `enable_with` | Freeze the values with `Grant::program` where applicable. Track the current request in the host | Match the host request and call `Grant::finish` |
| [Template](../crates/craft-plugin-review/src/card.rs) | A reviewed mapping through `enable_card` | Use `begin_preview` and keep its opaque request with the result. Invalidate it on edits | Pass that request to `finish_request` |
| [Tool](../crates/craft-plugin-review/src/tool.rs) | A registered host operation and target through `enable_tool` | Call `ToolGrant::begin` before each attempt. Retain its ticket with the staged result | Pass that ticket to `ToolGrant::finish` |

1. Keep one [Review](../crates/craft-plugin-review/src/lib.rs) with its live owner. A file picker uses `import_file`. A library choice uses `Entry::open`, retaining the digest of the enclosing suite. A direct byte import represents a snapshot and cannot observe a change on disk. Compare receipts before requesting consent. Even an identical reimport requires a new offer.
2. Define a host-owned target whose equality covers everything the result depends on. Include a document generation, native IDs, revision, selection generation, limits and the relevant media, crop or time range. Returning to the same selection after a switch must not revive an old approval. Separate file inputs and destinations need their own decisions.
3. Supply the reviewed **member** digest to `PreviewTask::start_reviewed`. Pass cancellation to each bounded work unit. Keep the latest request only. A late wake may ask the editor to repaint. It cannot select a document or apply a result. See [deadlines and recovery](preview-limits.md).
4. On the editor thread, resolve the current target again. Check the request, settings, locks, available IDs, source identities and any extra file approvals. Validate all staged changes before consuming the grant. A successful final check permits one adoption. If adoption fails, discard the proposal and request a fresh review.
5. Apply a complete native edit in one undo step. A report leaves history alone. A separate external write requires explicit destination approval, private staging and a final live check before publication. Undo of an editor edit cannot withdraw a published file.

## When ownership changes

| Event | Host action |
|---|---|
| Settings change or preview retry | Invalidate the old request before validating the replacement. Retire queued successes too. Preserve the draft if validation fails. |
| Close prompt opens | Keep the draft suspended while the user decides. Bind the prompt to the originating document. Cancelling with the same owner keeps its review. |
| Document switch, successful replacement or confirmed close | Advance the owner generation, clear its review, stop owned auditions, cancel workers, drop private caches and staged files, and invalidate pending picker responses. |
| Earlier dialog completes after a switch | Discard the old result, including failures. Avoid clearing a new review that happens to use the same slot. |
| Application quits | Retire package work and drop receivers. Native exports already committed to an independent queue follow their own lifecycle. |
| Project reopens | Load native output first. Inspect bounded records without opening a package. Require new consent before any regeneration, upgrade or migration. |

Use the optional [review event queue](review-events.md) to diagnose these transitions. A consumed event records SDK permission. It cannot prove that an undo record or file was written.

## Persist only what the editor can use

Keep native data separate from optional editing metadata. Bound the record, identify its schema independently of the package version, and record enough identity to detect a changed target. Never save a grant, ticket, private preview, picker answer or session handle. A missing, ambiguous or incompatible package keeps the native result. If an implementation cannot interpret an unfamiliar recipe, report that limitation and protect the original data within the format's bounds.

[Exact recovery](recovery.md), [package comparison](compare.md) and record migration answer different questions. Check the current output before offering a replacement. Show changes to the user and make undo restore the previous native result and record together. A newer package never implies permission to rewrite a project.

## Verification before enabling another handler

Use independent projects A and B with matching local item IDs. Start a preview on A and cancel closing it. Confirm the draft remains. Start another preview, switch to B, open a fresh review and deliver A's success, failure and picker answer in turn. B must retain its review and history. Repeat after switching back to A. Replace a suite sibling between consent and Apply. Verify refusal, then restore the file and confirm the retired grant stays invalid. Finally save a successful edit, remove the package, reopen in [inspection-only mode](safe-start.md) and check the native result and recovery message.

These are acceptance checks. The source snapshot has no executable verification for them.
