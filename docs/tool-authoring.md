# Make a typed tool

A tool packages one operation and its defaults. Choose a starter with `craft-ext tool new <kind> --id <owned-id>`. The available kinds are `audio`, `matte`, `rig`, `bodies`, `wipe` and `markers`. Audio starts from [Voice Lift](../examples/tools/VoiceLift.json). The ID identifies your tool across revisions.

## Edit a wipe

In a writable folder, substitute an ID you own.

```sh
craft-ext tool new wipe --id org.example.sweep
```

Open `org.example.sweep.json`. Keep the schema `craft.tool.1` and the `Wipe` command. Change the title and try setting `command.Wipe.softness` to `0.3` for a wider edge. Set `reverse` to `true` to mirror the sweep. The three integers in `version` identify the release of this tool. An editor reviews the packaged operation and controls access to the actual selection.

```sh
craft-ext tool pack org.example.sweep.json
craft-ext tool verify org.example.sweep.json org.example.sweep.craftplugin
craft-ext tool inspect org.example.sweep.craftplugin
craft-ext inspect org.example.sweep.craftplugin
```

Pack writes `<id>.craftplugin` in the current folder. Verify rebuilds the JSON and checks every package byte, so even a change to a single default requires repacking. Both inspectors show the requested access, operation and SHA-256 digest. Generic inspect also lists editor targets and any reported restrictions. The package stays Off. Enabling it requires a separate review in the editor.

## Keep a revision

Keep the original pair together. Copy the JSON to `second.json`, increment the last number in `version` and edit the defaults. Use a fresh output path.

```sh
craft-ext tool pack second.json --output second.craftplugin
craft-ext tool verify second.json second.craftplugin
```

Rust callers can use `craft_ext::tool::save(folder, &tool)` to save both files under the tool ID. The exporter checks both paths before writing and refuses to replace different content. If export stops after writing the JSON, retry with the same tool to complete the pair.
