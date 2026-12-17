# Reuse a named calculation in Studio

Open [SeaGlass](../examples/graphs/SeaGlass.json), choose **Edit blocks → Graph** and select **result**. Open **Fragments… → Pinned subgraphs** and choose **Load Dusk example**. The [editable source](../examples/graphs/Dusk.subgraph.json) is original kit example data under the repository licence.

1. Connect **image** to **result** and **amount** to **weight**. A field carries three channels. A scalar repeats one number across them. Try **wash** for **amount** to see why a color cannot supply the scalar input.
2. Expand **Calculation**. Dusk calls Shade twice. Each call adds a tint and a blend. Both blends use the same existing weight. The preview counts four added blocks and 16 total.
3. To try a warmer tint, change the vector in Shade. **Verify pin and connect** rejects the old pin. Review the whole document, choose **Accept changes and create new pin**, then reconnect the inputs. Use **Copy subgraph JSON** to keep this version for reuse. Paste it in the same panel and verify the pin to use it again.
4. Choose **Insert and preview**. Later consumers of the selected node now use the new result. Inspect the expanded nodes and choose **Keep program**. One undo restores the draft from before **Edit blocks**. **Cancel** discards the whole block editing session.

Keep the pinned JSON separately. Studio saves an ordinary editable block program and exports the same package as hand-wired blocks. Each insertion is independent. Changing a definition never changes a saved draft or requires an editor to load a library.

## Author SDK

Enable the existing `author` feature. Pass the expected SHA-256 from the revision you chose, independently of any replacement input. The embedded digest detects changes and does not authenticate the author.

```rust
use craft_plugin_review::{Draft, Subgraph};

fn apply_dusk(draft: &Draft, bytes: &[u8]) -> Result<Draft, String> {
    let graph = Subgraph::read(bytes)?;
    let pin = "ef6f083a53c4a25759a0f42cb8d98371de96b1a93df3508cb0ea80f5fcd32cb9";
    graph.insert(pin, draft, "result", &[("image", "result"), ("amount", "weight")])
}
```

Use `graph.expanded().cost()` for added slots and `graph.expanded().program()?` for the calculation. To author a revision, call `Subgraph::repin(edited_bytes)?` and retain its `source()?` and `pin()`. Use `Draft::prepare` and `Recipe::pack` as usual.

## Definition rules

- A `craft.subgraph.1` document is at most 32 KiB. Its entry names one of 1–16 unique definitions. Every definition must be reachable. The lowercase SHA-256 covers compact serde_json encoding of `[schema, entry, definitions]` in the example's struct field order, including every nested definition. Formatting outside strings is immaterial.
- Name each definition with an ASCII letter followed by letters, digits or underscores, up to 32 characters. Declare 1–8 ordered input pairs and a result type. A `field` accepts a scalar or triple. A `scalar` needs a provably repeated value, such as a number, slider, channel extraction or component-wise arithmetic on scalars. Extract a channel explicitly when in doubt.
- Use ordinary fragment math and controls. The final assignment returns the result. All inputs and steps must contribute. A line such as `second = call Shade first amount` binds earlier nodes in declared port order. Calls resolve only within the document. Unknown names, recursion, forward wires, host reads and output bundles are rejected.
- Each expanded definition including input slots must fit 128 blocks. Each call adds its full body. The destination also has a 128-block limit, counting existing branches once. Connect every entry port exactly once to the selected node or a predecessor, including the selected node at least once.
