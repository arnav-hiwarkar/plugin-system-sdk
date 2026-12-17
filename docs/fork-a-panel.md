# Make a split-tone control from Prism

Start in an empty folder with the development builds of `craft-ext` and
`craft-plugin-studio` on your path. Choose a dotted ID you own in place of
`org.example.inkwash` throughout. Keep the template and your copy under
different IDs so an editor can tell them apart.

## Copy the editable template

```sh
craft-ext templates --for photocraft --find Prism
craft-ext from Prism --id org.example.inkwash
```

Open `org.example.inkwash.json`. The template copy keeps its named program.
If you only have a packaged copy, the corresponding command in a separate
empty folder is `craft-ext fork Prism.craftplugin --id org.example.inkwash`.
That gives you numbered nodes. Use the template command above to follow
the named edits in this exercise.

## Connect a slider to the result

Find the last two lines inside the `program` array. Replace both with these
two strings, keeping the comma after the preceding line.

```json
"wash = slider 0.4 0 1 Ink wash",
"result = mix pixel tinted wash"
```

`wash` is the binding name. The slider starts at 0.4 and accepts 0 through 1.
**Ink wash** is the name you see in the panel. The final mix uses that same
binding to blend the input pixel with the two-color result. Leaving `amount`
in the mix would refer to the old binding.

To give the control a dial, add this top-level property after the closing
bracket of `program`, separating the two properties with a comma.

```json
"layout": {
  "Ink wash": {
    "section": "Finish",
    "view": "dial",
    "nudge": 0.05,
    "hint": "Use zero for the original colors or one for the full tint."
  }
}
```

The layout key matches the visible label, including spaces and capitals.
Change the top-level `"api"` value from `[1, 3]` to `[1, 36]` for the dial.
Keep the Portrait settings, schema and plugin version unchanged.

## Check the result before packing

```sh
craft-plugin-studio --panel org.example.inkwash.json
```

In **Try panel**, enter 0 in **Ink wash**, then 1. Look for the original
colors at zero and dark blue shadows with warm highlights at one. Focus
the dial and use the arrows. Shift makes a smaller adjustment. Change
**Shadow lift** too, then narrow the panel and widen it again. Both values
should survive. **Reset Ink wash** should return only the mix to 0.4.
Cancel the trial to keep the file's defaults.

For a picture of the initial panel and generated sample, use a new output
name on a desktop that can open Studio windows.

```sh
craft-plugin-studio --snapshot org.example.inkwash.json ink-first.png
craft-ext pack org.example.inkwash.json --for photocraft
craft-ext verify org.example.inkwash.json org.example.inkwash.craftplugin --for photocraft
craft-ext inspect org.example.inkwash.craftplugin
```

Check the ID and **Ink wash** in the inspection output. Verification checks
that the package matches the source and destination. It leaves the package
off. Review access and preview with a real selection separately in PhotoCraft.
