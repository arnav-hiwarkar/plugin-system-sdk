# Reviewing a saved native result

Keep the native result usable in every case. The editor owns its saved record,
selection checks and undo. The SDK answers one question about a completed library
scan. Is there one matching entry available for review in this host?

Call `recovery::resolve(saved, supported_schema, host, &catalog)` with the full
snapshot before search or favorites filtering. While a scan is pending or failed,
show that status separately. An empty successful scan is a real empty library.
Rejected files have no trusted identity and stay in the library diagnostics.

Pass `None` for manual edits, including a failed native fingerprint check, or
when no editing hint exists. Otherwise pass `Some(Saved { id, version, digest,
schema })` borrowing the member ID and lowercase SHA-256 digest. Use the exact
numeric version triple when recorded. Only a format that omitted the version
can supply `version: None`. No version string parsing or upgrade selection occurs.

| Result | What the editor can do |
| --- | --- |
| NativeOnly | Keep manual edits. Offer a separate new operation if appropriate. |
| NewerState | Keep the record intact for a newer editor. |
| Unsupported | Check the record format, ID, digest, catalog size and host support. Older schemas require explicit host handling too. |
| Missing | Choose a folder containing the original package and refresh. |
| Changed | Restore the original version and bytes. Another release with the same ID cannot substitute. |
| Conflict | Resolve conflicting files or duplicate exact sources, then refresh. |
| Current(entry) | Check the expected operation and route before offering review. |

Resolution examines at most 1,024 entries and refuses larger snapshots. It
performs no file I/O. A suite member matches by its own identity. The scanner's
conflict flag covers both the member and its suite. A standalone copy alongside
an identical suite member is ambiguous. With no version, the digest identifies
the candidate release. Conflicts on unrelated releases do not veto a match.

**Current describes the snapshot only.** On explicit user action, use
`entry.read()` to recheck the source bytes or `entry.open(&mut review)` to
recheck and start a fresh review with access off. Both verify the scanned suite
digest before extracting a member and checking its digest. The saved member
identity cannot establish which suite originally carried it. On failure, keep
the native result and offer a refresh. Revalidate the document and selection
before apply. Never restore approval from a saved record.

If a file check retires an import, the last status remains available for
inspection. All associated offers stop being current. Restoring the same
file or changing the receipt cannot reactivate that import. Reopen the exact
entry, check the newly displayed scope, then request fresh consent. Check
[record readers](host-profiles.md#can-a-recipient-change-a-saved-result)
separately from support for creating new results.

## Existing editor records

Native record versions are separate from package versions. Wave sheets, twisted ribbons, PhotoCraft patterns and FilmCraft audio use schema 1. Lathes and new FilmCraft wipes use schema 2. The
editor must bound and decode the record before using this helper. If a strict
decoder cannot extract a newer record's identity, report the unsupported format
locally without fabricating a hint.

* EffectCraft Surface stores ID, version ([u32; 3]) and digest in the mesh
  recipe. Check composition, layer, geometry and settings fingerprint. Require
  the Parametric surface operation and Tool route.
* FilmCraft WindowSweep stores a nested package identity in the optional
  craft_wipe_instance parameter (2,048 bytes maximum). Convert each [u64; 3]
  component with u32::try_from and reject overflow. Verify the cut, source
  fingerprints and transition parameters before offering regeneration.
  Schema 2 also binds the sequence rate and ticks per frame. Read schema 1
  through its own validator. Migrating that record requires a separate
  decision and fresh preview. Undo restores the prior record. Playback
  does not depend on the editing record. Leave unknown versions untouched.
* PhotoCraft Pattern stores ID, version ([u32; 3]) and digest in a private
  layer XMP packet (4,096 bytes maximum). Check ownership, canvas, color
  settings, pixels and the four named channels before replacing anything.
