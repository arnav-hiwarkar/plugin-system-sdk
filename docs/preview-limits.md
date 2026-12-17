# Background preview limits

Native `PreviewTask::start_interruptible` jobs have a 30-second budget measured with
`Instant` from the start call, including thread startup. This default applies to
every caller, including library scans. Plain `PreviewTask::start` has no deadline.
On wasm32 both methods still run inline and can block the caller.

The supervisor waits for the remaining budget and checks the clock again after
receiving the worker's reply. At or beyond the deadline it sets the stop flag and
returns a timeout error, even if a success was already in the channel. A result
accepted before the deadline remains available for a later UI poll. The supervisor
publishes one outcome and calls the wake callback once. Keep that callback short.
Remove the task on either terminal outcome. Recheck permissions and document
identity before adopting any successful result.

Dropping a task sets the same stop flag immediately and discards the receiver.
Neither cancellation nor timeout needs UI polling. A wake can still arrive after
the dialog closes. Workers should read the flag with `Ordering::Acquire` before
expensive operations and between bounded chunks, pass it through to decoders,
and return promptly when set. Keep work private until adoption. Discarding a
reply cannot undo side effects.

Both methods share two slots per SDK instance. An interruptible job uses one
supervisor and at most one worker per slot. The supervisor stops waiting on
completion, with no timer left sleeping until the deadline. The worker retains
its share of the slot until work returns or unwinds, even after timeout or dialog
closure. If both workers stall, further previews are refused until one exits.
A timeout does not forcibly terminate a thread, interrupt blocking I/O, reclaim
memory, or guarantee an exact wake time. Scheduling can delay the signal.
A hard execution limit would require isolation outside this mechanism.

## Regression cases

The native unit cases use channel handshakes and an injected remaining budget.
They cover expiry during blocked work without polling, slot retention through
late reply disposal, expiry at receipt of a success, cancellation on drop and
delivery of a timely result. No elapsed-time assertions are required.
