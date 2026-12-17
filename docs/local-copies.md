# Local package copies

The host asks the user for a source file and an existing, private local directory. Use a native picker within the host's permitted roots. Exclude network volumes, shared writable locations and untrusted parent directories. The SDK has no default location, recursive search, network operation or automatic startup action.

1. Call `craft_plugin_review::local_copy::Proposal::inspect(action, source, folder)`. Inspection only reads. Stage takes an original file. Retire and Restore take the exact managed path returned by the preceding operation.
2. Show `proposal.summary()` including the action, resolved source and destination, ID, version, full file SHA-256 and every affected entry. A suite moves as one file. Each member has its own status and digest. The confirmation digest always belongs to the entire file.
3. Drop the proposal on cancellation. On explicit confirmation consume that same proposal with `proposal.confirm(&expected_digest)`. Bind the user's choice to the whole displayed operation. A digest by itself cannot express which action or folder the user chose. Confirmation is synchronous. Serialize operations and let a started confirmation finish.
4. On success show the returned destination and refresh discovery. On failure show the error and inspect again before any retry. Activation, review, edits and grants are separate. Moving a file cannot revoke a running instance or change a document.

## Files and recovery

Stage uses the bounded package reader and validates either a single import or every suite member. It writes a separate file named `.craft-local-<sha256>.copy` with exclusive creation, syncs it and checks its bytes before publishing `craft-local-<sha256>.craftplugin` as a hard link. The original is only read. The dot file stays as a record of the managed copy. Both names refer to one set of bytes. Never edit them in place.

Retire publishes `craft-local-<sha256>.retired` and removes only the checked active name. Restore reverses this sequence. Discovery ignores both the retired and record names. All paths use the lowercase digest, independent of package-provided text. Distinct digests coexist. Discovery still reports identity conflicts and applies its own folder limits. A pre-existing destination, even a dangling link, blocks publication. Filesystems without hard links cannot publish copies.

The host must keep the directory stable during confirmation. The SDK rejects linked leaf selections, resolves parents, repeats inspection and checks the record and file contents. Unix compares device and inode. Other targets compare creation times, a weaker check that requires a trusted directory. Portable path operations cannot exclude another process swapping names between checks. A record is local bookkeeping, never proof of authorship or trust.

Publishing and unlinking are separate operations. On ordinary failure the service attempts to undo only names it just created and reports any unresolved cleanup. A crash may leave an incomplete record or both names. Inspect those paths manually and preserve the original. The service never sweeps the folder, overwrites collisions or automatically repairs ambiguous state.

## Command line

Choose an existing private local folder you control. Run the first line and review the resolved paths, action and affected entries. Repeat with the displayed operation key to commit the change.

```sh
craft-ext local-copy stage examples/suites/CutRoom.craftplugin Library
craft-ext local-copy stage examples/suites/CutRoom.craftplugin Library --confirm <operation-key>
```

Substitute the printed key for the placeholder. Use `retire` with the staged destination, then `restore` with the retired destination. Inspect and confirm each separately. The key covers the action, paths, digest and entry details. It does not authenticate the publisher. The CLI reopens the selection each time, so keep the directory stable between invocations. Add `--json` last for a structured report with the operation key, confirmation state and summary.

If the file operation succeeds but printing the receipt fails, the command exits with status 2. Check the destination before attempting any further operation.

## Active reviews

The file picker and the library bind a review to the exact bytes read. At consent and again when consuming the grant, the SDK reads at most one bounded package and checks its digest. For a suite this includes every sibling. If the file is missing or different at either checkpoint, review the package again. Restoring a retired copy cannot revive an invalidated grant. A change and restoration between checks is not observable. There is no watcher and no file read on every repaint or rendered frame.

An import supplied directly as bytes has no source path. Hosts that need file revalidation must use `Review::import_file` or `Entry::open`. Saved native results never depend on those files remaining installed.

## File identity during a read

The shared reader compares the opened file and final path with the initial
size, identity and revision. Unix uses the device, inode, change time and
link count as well as the modification time. It allows stable hard links for
managed copies. Preset and stroke pickers still require a single link on Unix.
On other platforms the identity check uses available creation timestamps.
Filesystems without those timestamps can refuse file-based review. Reopen
from a supported local folder. Keep the directory stable during review.
