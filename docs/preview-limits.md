# Background preview limits

All native `PreviewTask` launches share a 30-second budget per job, including
thread startup. Use `start_reviewed` for a package and `start_interruptible`
for other work such as library scans. Plain `start` uses the same deadline
and discards interrupted results, but the closure cannot observe the stop
flag and may hold a slot until it returns. On wasm32 all three methods run
inline and can block the caller.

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

All three methods share two slots per SDK instance. Each native job uses one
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

## Repeated failures and recovery

Pass the reviewed **member** digest to `PreviewTask::start_reviewed` for private package work. This adds the same deadline and worker limit as `start_interruptible` on desktop. Ordinary validation errors, cancellation, superseding a job and failing to acquire a slot do not trigger a pause. Two worker failures or timeouts, including one of each, pause new reviewed tasks and new approvals for that exact build in this process. The pause does not change a project, interrupt unrelated entries, or retroactively undo completed work.

Open the local library, select that package and inspect the session counts. When its pending count reaches zero, choose **Allow another preview attempt**. This clears only the selected build's counters. Approval is separate. For a timeout try a smaller input. If the problem repeats, keep the package off. A worker can still hold a slot after its timeout and the reset never releases that slot.

Activity records contain digest and aggregate counts only. Completed means the worker returned a result, before the editor checks that it still belongs to this document. The SDK keeps up to 128 builds in memory, rotating idle unpaused records first. No grants, paths or history are written to disk. Restart clears the history. A process abort cannot be caught here. Use inspection-only startup when diagnosing a repeatable crash.

Library scans, ordinary native playback, publication and other work with no reviewed member use separate paths. They cannot be attributed to a build merely because a package window is visible.

## Superseding an interactive draft

Use `interrupt()` on a task to retire a request while retaining
its final wake. Even a success already waiting in the channel is discarded
when polled after interruption. `is_interrupted()` distinguishes an explicit
stop from an ordinary render failure or timeout. Drop the retired task on its
terminal result. Studio keeps one pending render per sample view and starts
only the latest valid draft once that wake arrives and the edit delay elapses.
A timeout still cannot reclaim a slot from a worker that ignores cancellation.
