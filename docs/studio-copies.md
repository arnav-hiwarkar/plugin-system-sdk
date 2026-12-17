# Manage local copies in Studio

Open **Package library…** and use **Choose folder…** to select an existing local library. Your current draft, including unsaved edits, stays open. Choose **Back to draft** to resume it.

1. Choose **Stage a copy…** and select an original `.craftplugin` package or suite. Studio shows both full paths, the file ID and version, the whole-file SHA-256 and every entry with its own digest. A suite stays together. Check the whole file even if you only need one entry.
2. Choose **Cancel** or press Escape to leave the proposal without writing. **Confirm stage** creates a separate managed copy. Keep the original for editing. Leave the hidden `.craft-local-<digest>.copy` file in place alongside the copy. The folder must support hard links.
3. Choose **Back to library** to see the refreshed list. All entries stay off. This procedure never installs a package, runs it or grants access.
4. To hide a copy from discovery, choose **Retire a copy…** and select the exact staged `craft-local-<digest>.craftplugin` in that folder. Review the move and choose **Confirm retirement**. To bring it back, choose **Restore a copy…**, pick the resulting `craft-local-<digest>.retired` file and choose **Confirm restore**.

A changed source, an unrelated file or an occupied destination can prevent confirmation. Review the error, check the folder and start a fresh proposal. Studio never replaces an existing file. If a copy succeeded but the list failed to refresh, use **Refresh** in the library. Clear search and favorites filters if a package is missing.
