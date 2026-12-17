# Package presets

Open **Package presets** in the package controls. Set the numbers and colors you want, then choose **Copy preset**. Save the clipboard text in your own notes or share it with someone using the same package build. This includes all scalar rows, even those on other tabs or behind a switch.

To reuse a preset, focus **Paste preset JSON**, paste the text and edit it if needed. Tab moves to **Apply to draft**. Activate it to check the entire preset and replace the draft values together. An error leaves the draft intact. **Reset numbers** restores every scalar to its package default and preserves colors. Preview and commit with the host's usual controls.

The clipboard panel never reads the clipboard on its own, grants access, enables a package or starts a job. The editable text and feedback use temporary egui state scoped to this panel and package identity. Copying, typing and opening the panel leave the draft untouched.

## Save and reopen a desktop preset

In a numeric package review, choose **Save preset…** and pick a new local filename ending in `.json`. Check the path, then choose **Save new preset**. Choosing a path alone writes nothing. The host stages and verifies the bytes, then publishes without overwriting anything. Use a trusted, stable folder on a filesystem that supports hard links.

After reopening the same package build, choose **Load preset…**. Choose one regular JSON file and check the displayed path before **Read preset once**. The panel shows each proposed change, including hidden controls and individual RGB channels. **Use reviewed settings** copies that snapshot into the draft and invalidates the previous preview. Changing the file after reading does not change the snapshot. To read another revision, cancel and choose the file again.

**Cancel preset** discards a pending decision. **Retry picker** reuses an unanswered request. A changed draft or closed review invalidates the choice. Neither operation stores a project, a grant or automatic startup defaults. Review and apply the result in the editor as usual.

## Format 1

One UTF-8 JSON object, at most 8,192 bytes including whitespace. An illustrative package with two scalar controls and one color produces this shape.

```json
{"format":1,"id":"studio.grade","version":[1,2,3],"digest":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","controls":[["Gain",0.75],["Invert",1.0]],"rgb":[[1.0,0.5,0.0]]}
```

All six fields are required. Unknown and repeated fields are rejected. The ID, three version components and digest must match the current review exactly. These fields identify the destination and convey no permission or proof of authorship. A rebuild with a different digest needs a new preset.

- Supply every scalar as an ordered pair of exact label and finite number. The reviewed package defines the range and kind. Integers use whole numbers, switches use 0 or 1 and choices use zero-based whole indexes.
- Supply one ordered triple per color, with each channel in [0, 1]. These are the host's numeric values without display conversion. Color names are unavailable through this API. The exact digest, package order and draft length determine the color bindings.
- Use an empty array for an absent group. At least one binding is required. The limit is 32 bindings total, including up to eight colors. Each color counts once and occupies three draft slots.

## Host integration

Use the host's egui with AccessKit and clipboard support. Call `preference_panel!(ui, status, controls, values)` with `&mut egui::Ui`, `&Status`, `&[Control]` and `&mut [f32]` from one reviewed offer. Pass the full draft in `Offer::defaults()` order, with scalars first. Use the returned boolean to invalidate the preview only when the draft changes. The panel uses English labels like the shared control panel.

The same checks are available without egui through `preferences::encode(status, controls, values)`, `preferences::apply(status, controls, values, text)` and `preferences::reset(controls, values)`. Encoding returns a string. Both edits return a change flag. All three return a static error message on failure.


For desktop file support, own one `preferences::files::Files` per review. Pass it by mutable reference to `preset_files!(ui, files, status, controls, values)`. Route `Response::picker` to the native picker. Answer only a live ticket with `Files::selected`, and use `Response::changed` to invalidate preview results. Reset or drop the state on dismissal, replacement and document close. Keep paths and controls out of automated UI passes. The host owns permission for the local file and remains responsible for validating the current package and target. The SDK does bounded synchronous I/O and checks file metadata, so use local storage.

## Exact color entry

A declared color keeps its named picker. Expand **RGB values** under that color for separate Red, Green and Blue fields. Enter normalized values from 0 to 1. Changing one numeric field leaves the other two components untouched, including values between 8-bit steps. The editor's **Reset** button restores just that color from the package. Studio's trial uses the values at the start of the trial. Editing a package default in Studio writes the proposed default itself.

The shared `color_panel!(ui, offer, values)` uses the draft layout above. It returns true only on an actual value change. A host may supply its native color picker as a fourth argument. The picker receives the UI, a temporary normalized RGB triple and the label ID. Return true on edit. A non-finite or out-of-range triple is discarded together. The host owns the picker and all input handling.
