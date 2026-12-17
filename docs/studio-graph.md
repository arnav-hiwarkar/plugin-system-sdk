# Wire a Grade in Studio

Open [SeaGlass](../examples/graphs/SeaGlass.json) in Studio and choose **Edit blocks → Graph**. This Grade blends a mineral tint into a band of green intensities. The rising mask feeds two calculations. Multiplying it by its complement protects both ends of the range.

1. Choose **rise** from the node menu. Rename it **envelope** under the map. Both consumers still use that node.
2. Click the right dot on **envelope**, choose **Find output**, then click **amount** on **result**. The tint now extends into the highlights. Click an input while no wire is active to follow it back to its source.
3. Restore the band by wiring **weight** to **result → amount**. You can also select the destination and use its input menus below the map. **Add block** appends a node before any output bundle. Pick its operation and name below the map. **Insert before** makes room for another input.
4. Check the sample and the full graph cost. Turn off **Preview selected block** before choosing **Keep program**. One undo restores the previous draft. **Cancel** abandons the entire edit.
5. Choose **Save for editor…** and a compatible editor. Studio checks that the editable JSON builds the matching package. Reopen the JSON to keep node names. Saving does not install or enable the package.

## What the map counts

Each expanded block occupies one slot, including unused branches. A wire shares a result without copying its upstream nodes. **Fragments…** shows projected expansion before insertion, including repeated passes. The graph reports the total after insertion. Register and scratch predictions use the full CPU plan at default settings, even during branch preview. They exclude image buffers, GPU storage and editor staging.

Each operation defines its input count and names. The field carries three channels. Scalars repeat across them and RGB uses the same representation. The terminal output bundle has three adapter-specific inputs and no outlet. A wire can only replace a port with an earlier node. Use **Earlier** or **Later** to reorder independent calculations. This ordering excludes cycles. Reconnect consumers before deleting a node. Invalid names or values must be fixed before keeping the program.

**List** and **Graph** edit the same program. Layout follows dependency depth and is recalculated on edits. Scroll in both directions or jump by name. Changing the program clears a pending wire. Existing JSON-only bindings remain in the JSON editor.
