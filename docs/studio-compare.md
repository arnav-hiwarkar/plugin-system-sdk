# Compare a package in Studio

Open **Package library…**, choose a folder and inspect an entry. Choose **Compare version…** and pick a local `.craftplugin` file. For a suite entry Studio compares the entire collection. Try Aureole in First Light against the standalone Aureole package to see removed entries and the dropped suite requirement.

Read the prior and candidate IDs, versions and SHA-256 digests together. A matching version can hide changed bytes. Check the access requests, new requirements, reader and saved data changes, and reduced host support for each entry. Removed and lowered requirements follow the entry list. Different IDs deserve a separate identity check.

Use Tab and Shift+Tab to move through the wrapped results. Escape returns to the library, then to the draft. Cancelling the picker clears the previous comparison. If the inspected file changed, refresh the library and inspect it again.

The report describes the selected bytes at comparison time. It is advisory only. Studio keeps the candidate path out of the report, writes no files, installs or enables nothing, grants no access and leaves unsaved edits intact.
