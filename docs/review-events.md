# Observe a local review

Call `let events = review.observe();` before the picker or library opens an entry. Keep the returned handle in a host diagnostics view. Call `events.snapshot()` to obtain up to 64 records in sequence order. A second handle observes the same queue until the last handle is dropped. No package can subscribe, receive callbacks or acquire a grant through the queue.

| Event | Meaning |
|---|---|
| Imported or ImportRefused | The SDK accepted or declined one import attempt. Accepted imports start with access off. |
| Retired or ReceiptChanged | Discard prior approvals and work. Old grant handles can be dropped after the next import. |
| ConsentRefused | The SDK rejected a request to enable. Dismissing a dialog before the host asks for consent creates no such event. |
| Granted | The sequence number identifies one grant inside this queue. |
| Cancelled | The grant was cancelled explicitly or dropped without successful consumption. |
| Consumed | The final SDK checks accepted one adoption. The host still owns the native edit or file operation and may fail it. |

A terminal event carries the original grant sequence. Missing older records indicate bounded eviction. Never use the log as an authority or replay mechanism. There are no timestamps, paths, identities, digests, settings, document contents or error strings. The SDK never writes the queue to disk or sends it elsewhere. Preview outcomes are separate [session counters](preview-limits.md).
