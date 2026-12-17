# Convert an operation graph in Studio

Open **Tool designer… → Open operation graph…** and select a local [operation graph](compose.md). Studio reads one regular JSON file up to 32 KiB. It checks the schema, connections, output and native tool limits before offering conversion. A graph can contain at most six steps on one connected path. An invalid file leaves the current controls and any unfinished JSON intact.

## Review the result

Read the steps from top to bottom. Connections determine the order, even when nodes appear in a different order in the file. Each graph produces one tool with one native edit.

| Path | Editor | Result after artist approval |
| --- | --- | --- |
| Selection → Curves | PhotoCraft | One to four editable adjustments masked by the current selection, including feathering |
| Channels → Curves | PhotoCraft | A new alpha channel combined from two chosen channels and editable adjustments masked by that coverage |
| Mask → Repair or Curves | PhotoCraft | A private selection-limited matte, an optional correction layer and up to four Curves layers. At least one edit is required |
| Tile → Cycle | EffectCraft or FilmCraft | A procedural loop on a chosen solid or a new generated bin item. The tile is private to the edit |
| Quiet → Notes | FilmCraft | Reviewed linked cuts, optional caption remapping and individually approved join comments or marker moves |

Check the required capabilities, editor routes, permissions and package SHA-256. Expand **Compiled tool JSON** to inspect the exact settings, including values with no dedicated control. No project data is read in Studio. Each recipient starts with access off.

## Convert and save

Choose **Cancel import** to return to your draft or **Convert to editable tool** to use the reviewed snapshot. If there are unsaved edits, **Keep editing** returns to the prior draft, including unfinished JSON. **Discard tool edits** confirms replacement.

The converted tool stays unsaved until you choose **Save JSON and .craftplugin…**. Changes to the controls update the package inspection and digest. Use **Advanced JSON** for precise settings. The editable declaration must fit 16 KiB. Choose a folder where both output names are unused. A failed save leaves your changes in the designer.

Keep the original graph separately. Saving creates tool JSON and the matching package. It does not write graph connections or modify the input. To pick up later graph changes, open the file again and review the new result.

For a separate, editable copy of the graph after changes, use **Save operation
graph copy…** and choose an unused path. The copy uses generated step names
and preserves the order and values of the current tool. Studio checks the
compiled bytes against the tool before writing. The copy does not mark a
tool or package as saved. See [graph export and limits](compose.md#go-back-from-a-tool-to-editable-steps).
