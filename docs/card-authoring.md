# Make a two-control card

A card proposes text for one headline and a visibility setting for one badge. The editor owns the document and the mapping to those two properties. You can build and check a card offline without opening an editor.

## Start a score card

In a writable folder, replace `org.example.score` with an ID you own.

```text
craft-ext card new --id org.example.score
```

Open `org.example.score.json`. Change `title` to “League score”, `headline.label` to “Score” and `headline.default` to “2–1”. Set `badge.label` to “Final” and `badge.default` to the JSON boolean `true`. Keep the slot IDs stable when changing labels. The headline limit counts UTF-8 bytes. A short string can still be too wide for the selected title.

```text
craft-ext card pack org.example.score.json
craft-ext card verify org.example.score.json org.example.score.craftplugin
craft-ext card inspect org.example.score.craftplugin
```

Pack writes `<id>.craftplugin` in the current folder. Verify rebuilds from the editable file, compares package bytes and checks the imported card through the review API. Inspect needs only the package and shows its identity, controls, defaults and digest. All three leave the card Off. A successful check says nothing about a particular editor build, selection or layout.

## Keep a revision

Commands refuse to overwrite different content. An identical output is safe to retry. Keep the first JSON alongside its package. Make a copy called `second.json`, increment the last number in `version` and edit the defaults.

```text
craft-ext card pack second.json --output second.craftplugin
craft-ext card verify second.json second.craftplugin
```

For an independent design, start with a different owned ID. See [GuestCard](../examples/cards/GuestCard.json) and [LeagueScore](../examples/cards/LeagueScore.json) for two starting points.

In a supporting editor, select the intended instance, map both properties and review the requested changes. Enable only the package you intend to use. Check the native preview before applying. If the target changes, review the mapping again. A changed package needs its own review.

## Adapter contract

Call `invalidate_preview` before resolving a replacement target. Call `begin_preview` with the current binding and render from the returned request's `values()`. Retain that request with the result. Check `is_cancelled()` during long work, then call `finish_request` on the live target at adoption. Even a retry with identical text and visibility retires the old result. A failed retry leaves no applicable preview. The earlier value-only methods remain for synchronous callers and cannot consume a request-backed preview.
