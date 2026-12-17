# R14 · Export one QOI still

The native host owns the frame grant, the file picker and confirmation. This module handles one local file. It cannot render a timeline, choose a path from settings, overwrite a file, export a sequence or upload media.

[still.json](../examples/picture/still.json) is an original settings example with a 64 MiB encoded size limit. The regression pixels and wire vector are original synthetic fixtures. The encoder uses the RGB, RGBA and run chunks from the [QOI 1.0 specification](https://qoiformat.org/qoi-specification.pdf). It preserves hidden RGB and does no color conversion. The profile must match the supplied frame. Use `srgb` for sRGB channels with linear alpha or `linear` for all linear channels. Neither embeds an ICC profile.

## Native adapter

1. Deserialize `picture::Picture` with serde and call `validate()`. Obtain explicit authorization for the specific source revision and frame. Render packed, top-down, straight RGBA8. Ask the user for a new absolute local `.qoi` file in a trusted, stable directory.
2. On a worker, call `settings.preview(picture::Frame { width, height, profile, rgba }, &path, || cancellation.is_cancelled())`. The frame must contain 1 to 16,777,216 pixels. The encoded limit includes header and trailer and must be 23 to 83,886,102 bytes. Cancellation is checked every 4,096 pixels and between 64 KiB hash and write chunks. A blocking filesystem operation can delay cancellation.
3. Display `preview.receipt()` with the resolved destination, dimensions, profile, byte count and lowercase SHA-256 of `preview.bytes()`. Keep the receipt local. Preview creates no file. Any change to settings, source, permission or destination invalidates the review. Drop it and preview again.
4. On explicit confirmation, recheck the live grant and source identity. Consume `preview.write(|| cancellation.is_cancelled())` on a worker. Keep cancellation connected to revocation and changes during writing. The call takes no replacement path or data. Success returns the receipt for the reviewed bytes.

The writer exclusively creates a sibling temporary file, writes and syncs it, then checks cancellation before publishing by hard link. A competing file wins even after confirmation. Filesystems without hard links fail without a copy fallback. Cancellation after publication cannot retract a file. Cleanup of the staging name is best effort on drop, so a crash or denied removal can leave a temporary file. Directory durability across power loss is outside this contract.

The host must enforce local storage and allowed roots, including rejecting remote mounts or device paths. Path resolution alone cannot enforce that policy or protect against concurrent replacement of the staging file or its parent directory. Do not use an untrusted shared directory. This SDK primitive grants no automation access.
