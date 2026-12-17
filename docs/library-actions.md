# Saved actions and package previews

Select an eligible package in the local library, give it a name and choose **Save action for this session**. Expand **Saved actions**, type a name and press Enter. Search ignores case. Enter opens an exact name or a single unambiguous match. With several matches, choose a review button or narrow the search. Studio opens inspection only.

Each library holds up to 32 names of 1–48 characters. Refresh keeps them. Forget or closing the library instance clears them. An action records only the name, file path, package ID, version and digest. A missing, changed, conflicting or incompatible package cannot open through the action. Restore the exact file and refresh, or remove the action and save a new one on the selected replacement. Opening still goes through the host’s ordinary file check and starts Off. No access or previous settings carry over.

The selected package can show a sample card with up to 64 headline characters and badge state, a wipe edge diagram, or up to six color swatches and three control positions. Bar percentages show positions within declared ranges. These are static illustrations of metadata. Browsing reads no document, runs no plugin and never renders a frame.

## Review a changed build

Select an entry before pressing **Refresh**. The library compares that one
entry with the next successful scan of the same folder. It follows the file
path, entry ID and suite ID across sorting and version changes. A moved
file, missing member or conflict needs a new selection. Filters stay in place.
Choose **Clear filters** if the replacement no longer appears in Favorites.

Expand **Changes since last scan** to see both digests, changed access,
capability requirements, saved editor changes or reduced host support.
Repacking another suite member also changes the suite digest. Review those
changes before opening the entry. Refresh keeps at most one prior descriptor
during the scan. The report contains no active review or document data.
**Review · Off** checks the selected file again and begins a new review.
Refresh alone cannot change a project, reassign an action or approve a build.

## During a scan

The file count includes rejected files. **Cancel scan** discards the entire
pending result, including rows already inspected. Select **Refresh** to retry.
Studio also stops an unfinished scan when returning to the draft. Cancellation
is cooperative between file reads. An individual read can still block a worker.

The panel reuses one sorted list of row indices while the scan, search,
Favorites and filter are unchanged. It checks current eligibility separately.
No permissions or package bytes enter that cache.

If a refresh is cancelled or fails, retry in the same folder to compare with
the prior selection. Choosing another folder clears that comparison. When
a refresh loses the original entry or hides it behind filters, click a row
or use the arrow keys in search before pressing Enter.
