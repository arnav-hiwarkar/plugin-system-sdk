//! Single private result. Native editors pass frozen inputs, a cancellation handle and a repaint callback.

use crate::health::{Outcome, Ticket};
use std::sync::mpsc::{Receiver, TryRecvError, sync_channel};

use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

#[cfg(not(target_arch = "wasm32"))]
use std::time::{Duration, Instant};

#[cfg(not(target_arch = "wasm32"))]
const PREVIEW_LIMIT: Duration = Duration::from_secs(30);

static ACTIVE: AtomicUsize = AtomicUsize::new(0);

struct PreviewSlot(&'static AtomicUsize);

impl PreviewSlot {
    fn acquire(active: &'static AtomicUsize) -> Result<Self, String> {
        let mut count = active.load(Ordering::Relaxed);
        while count < 2 {
            match active.compare_exchange_weak(count, count + 1, Ordering::Relaxed, Ordering::Relaxed) {
                Ok(_) => return Ok(Self(active)),
                Err(current) => count = current,
            }
        }
        Err("Two previews are still running. Wait for one to finish and preview again.".to_string())
    }
}

impl Drop for PreviewSlot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Keep one in-flight task per dialog. Grant lifetime controls cancellation and each editor validates adoption.
#[derive(Debug)]
pub struct PreviewTask<T> {
    result: Receiver<Result<T, String>>,
    interrupt: Arc<Interrupt>,
}

// A linked grant can set the decoder flag as it unwinds. Only the task owner
// can abandon a result, so grant teardown cannot mask a worker panic.
#[derive(Debug, Default)]
struct Interrupt {
    abandoned: AtomicBool,
    stop: Arc<AtomicBool>,
}

impl<T> Drop for PreviewTask<T> {
    fn drop(&mut self) {
        self.interrupt();
    }
}

impl<T> PreviewTask<T> {
    /// Signal a superseded job while retaining the receiver for its final wake.
    /// A later poll will discard a queued success as well as any late success.
    pub fn interrupt(&self) {
        self.interrupt.abandoned.store(true, Ordering::Release);
        self.interrupt.stop.store(true, Ordering::Release);
    }

    /// True only for an explicit interruption by the owner. A timeout, worker
    /// refusal or dropped grant is still a result that the UI should explain.
    pub fn is_interrupted(&self) -> bool {
        self.interrupt.abandoned.load(Ordering::Acquire)
    }
}

impl<T: Send + 'static> PreviewTask<T> {
    /// Compatibility entry point for jobs without a stop flag. The native
    /// deadline and result retirement still apply. Prefer start_interruptible
    /// for expensive work so it can release the slot early.
    pub fn start(work: impl FnOnce() -> Result<T, String> + Send + 'static, wake: impl FnOnce() + Send + 'static) -> Result<Self, String> {
        Self::start_interruptible(move |_| work(), wake)
    }

    fn launch(
        slot: PreviewSlot,
        interrupt: Arc<Interrupt>,
        work: impl FnOnce(&Arc<PreviewSlot>) -> Result<T, String> + Send + 'static,
        wake: impl FnOnce() + Send + 'static,
    ) -> Result<Self, String> {
        let (tx, rx) = sync_channel(1);
        let run = move || {
            let slot = Arc::new(slot);
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&slot)))
                .unwrap_or_else(|_| Err("Preview failed. No result was applied.".into()));
            drop(slot);
            let _ = tx.send(result);
            wake();
        };
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::Builder::new().name("craft-preview".into()).spawn(run).map_err(|e| format!("Cannot start a preview. {e}"))?;
        #[cfg(target_arch = "wasm32")]
        run();
        Ok(Self { result: rx, interrupt })
    }

    /// Bridge native decoders that take a stop flag. Dropping the task signals interruption
    /// without handing the decoder any access to the grant or its revocation state.
    /// Native jobs have a 30-second cooperative deadline. Expiry signals the worker and
    /// reports an error even if it keeps running. Web jobs still run inline without a timer.
    pub fn start_interruptible(
        work: impl FnOnce(Arc<AtomicBool>) -> Result<T, String> + Send + 'static,
        wake: impl FnOnce() + Send + 'static,
    ) -> Result<Self, String> {
        Self::start_with(None, work, wake)
    }

    /// Supply the reviewed member digest, even when the package came from a suite.
    pub fn start_reviewed(
        digest: &str,
        work: impl FnOnce(Arc<AtomicBool>) -> Result<T, String> + Send + 'static,
        wake: impl FnOnce() + Send + 'static,
    ) -> Result<Self, String> {
        Self::start_with(Some(Ticket::begin(digest)?), work, wake)
    }

    fn start_with(
        ticket: Option<Ticket>,
        work: impl FnOnce(Arc<AtomicBool>) -> Result<T, String> + Send + 'static,
        wake: impl FnOnce() + Send + 'static,
    ) -> Result<Self, String> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let started = Instant::now();
            Self::start_timed(&ACTIVE, ticket, work, wake, move || PREVIEW_LIMIT.saturating_sub(started.elapsed()))
        }
        #[cfg(target_arch = "wasm32")]
        {
            let signal = Arc::new(Interrupt::default());
            let worker = signal.stop.clone();
            Self::launch(
                PreviewSlot::acquire(&ACTIVE)?,
                signal,
                move |_| {
                    let mut ticket = ticket;
                    if let Some(t) = &mut ticket {
                        t.outcome = Outcome::Failed;
                    }
                    let result = work(worker);
                    if let Some(t) = &mut ticket {
                        t.outcome = if result.is_ok() { Outcome::Complete } else { Outcome::Refused };
                    }
                    result
                },
                wake,
            )
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn start_timed(
        active: &'static AtomicUsize,
        ticket: Option<Ticket>,
        work: impl FnOnce(Arc<AtomicBool>) -> Result<T, String> + Send + 'static,
        wake: impl FnOnce() + Send + 'static,
        remaining: impl FnMut() -> Duration + Send + 'static,
    ) -> Result<Self, String> {
        let signal = Arc::new(Interrupt::default());
        let worker = signal.clone();
        Self::launch(PreviewSlot::acquire(active)?, signal, move |slot| supervise(slot, worker, work, remaining, ticket), wake)
    }

    /// Take the result once, without blocking the UI. Remove the task on either terminal outcome.
    pub fn poll(&self) -> Option<Result<T, String>> {
        match self.result.try_recv() {
            Ok(Ok(_)) if self.is_interrupted() => Some(Err("Preview cancelled.".into())),
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err("Preview worker stopped. Preview again.".into())),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn supervise<T: Send + 'static>(
    slot: &Arc<PreviewSlot>,
    signal: Arc<Interrupt>,
    work: impl FnOnce(Arc<AtomicBool>) -> Result<T, String> + Send + 'static,
    mut remaining: impl FnMut() -> Duration,
    mut ticket: Option<Ticket>,
) -> Result<T, String> {
    use std::sync::mpsc::RecvTimeoutError;

    let expired = |ticket: &mut Option<Ticket>| {
        let stopped = signal.stop.swap(true, Ordering::AcqRel);
        if let Some(t) = ticket {
            t.outcome = if stopped { Outcome::Cancelled } else { Outcome::Timeout };
        }
        Err("Preview timed out. Try a smaller selection or preview again.".into())
    };
    if remaining().is_zero() {
        return expired(&mut ticket);
    }
    let (tx, rx) = sync_channel(1);
    let lease = slot.clone();
    let worker = signal.stop.clone();
    std::thread::Builder::new()
        .name("craft-preview-work".into())
        .spawn(move || {
            let result = if worker.load(Ordering::Acquire) { Err("Preview cancelled.".into()) } else { work(worker) };
            drop(lease);
            let _ = tx.send(result);
        })
        .map_err(|e| format!("Cannot start preview work. {e}"))?;
    let result = rx.recv_timeout(remaining());
    if remaining().is_zero() {
        return expired(&mut ticket);
    }
    let (outcome, value) = match result {
        Ok(Ok(value)) => (Outcome::Complete, Ok(value)),
        Ok(Err(reason)) => (Outcome::Refused, Err(reason)),
        Err(RecvTimeoutError::Timeout) => return expired(&mut ticket),
        Err(RecvTimeoutError::Disconnected) => (Outcome::Failed, Err("Preview failed. No result was applied.".into())),
    };
    if let Some(t) = &mut ticket {
        t.outcome = if signal.abandoned.load(Ordering::Acquire) { Outcome::Cancelled } else { outcome };
    }
    value
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    const OPEN: Duration = Duration::from_secs(3600);

    #[test]
    fn timeout_wakes_without_polling_and_late_work_keeps_its_slot() {
        static JOBS: AtomicUsize = AtomicUsize::new(0);
        let other = PreviewSlot::acquire(&JOBS).unwrap();
        let (entered, running) = sync_channel(1);
        let (release, blocked) = sync_channel(1);
        let (wake, awake) = sync_channel(1);
        let (late, discarded) = sync_channel::<()>(1);
        let (started, wait_for_start) = sync_channel(1);
        let mut budget = [OPEN, Duration::ZERO].into_iter();
        let task = PreviewTask::start_timed(
            &JOBS,
            None,
            move |stop| {
                entered.send(stop).unwrap();
                started.send(()).unwrap();
                blocked.recv().unwrap();
                Ok(late)
            },
            move || wake.send(()).unwrap(),
            move || {
                let left = budget.next();
                if left == Some(Duration::ZERO) {
                    wait_for_start.recv().unwrap();
                }
                left.unwrap_or_default()
            },
        )
        .unwrap();
        let stop = running.recv().unwrap();
        awake.recv().unwrap();
        assert!(stop.load(Ordering::Acquire));
        assert!(task.poll().unwrap().unwrap_err().contains("timed out"));
        drop(task);
        assert!(PreviewSlot::acquire(&JOBS).is_err());
        release.send(()).unwrap();
        assert!(discarded.recv().is_err());
        assert!(PreviewSlot::acquire(&JOBS).is_ok());
        drop(other);
    }

    #[test]
    fn expired_at_receipt_rejects_even_a_queued_success() {
        static JOBS: AtomicUsize = AtomicUsize::new(0);
        let (wake, awake) = sync_channel(1);
        let mut budget = [OPEN, OPEN, Duration::ZERO].into_iter();
        let task =
            PreviewTask::start_timed(&JOBS, None, |_| Ok(42), move || wake.send(()).unwrap(), move || budget.next().unwrap_or_default()).unwrap();
        awake.recv().unwrap();
        assert!(task.poll().unwrap().unwrap_err().contains("timed out"));
    }

    #[test]
    fn interrupt_keeps_the_completion_signal_for_coalescing() {
        static JOBS: AtomicUsize = AtomicUsize::new(0);
        let (entered, running) = sync_channel(1);
        let (release, blocked) = sync_channel(1);
        let (wake, awake) = sync_channel(1);
        let task = PreviewTask::start_timed(
            &JOBS,
            None,
            move |stop| {
                entered.send(()).unwrap();
                blocked.recv().unwrap();
                assert!(stop.load(Ordering::Acquire));
                Ok(())
            },
            move || wake.send(()).unwrap(),
            || OPEN,
        )
        .unwrap();
        running.recv().unwrap();
        task.interrupt();
        assert!(task.poll().is_none());
        release.send(()).unwrap();
        awake.recv().unwrap();
        assert!(task.is_interrupted());
        assert_eq!(task.poll(), Some(Err("Preview cancelled.".into())));
    }

    #[test]
    fn plain_start_also_retires_completed_results_on_close() {
        let (wake, awake) = sync_channel(1);
        let task = PreviewTask::start(|| Ok(42), move || wake.send(()).unwrap()).unwrap();
        awake.recv().unwrap();
        task.interrupt();
        assert!(task.is_interrupted());
        assert_eq!(task.poll(), Some(Err("Preview cancelled.".into())));
    }

    #[test]
    fn owner_can_retire_a_completed_but_unpolled_success() {
        static JOBS: AtomicUsize = AtomicUsize::new(0);
        let (wake, awake) = sync_channel(1);
        let (result, held) = sync_channel::<()>(1);
        let task = PreviewTask::start_timed(&JOBS, None, |_| Ok(result), move || wake.send(()).unwrap(), || OPEN).unwrap();
        awake.recv().unwrap();
        assert!(!task.is_interrupted());
        task.interrupt();
        assert!(task.poll().unwrap().is_err());
        assert!(matches!(held.try_recv(), Err(TryRecvError::Disconnected)));
    }

    #[test]
    fn dropping_an_active_task_signals_the_worker() {
        static JOBS: AtomicUsize = AtomicUsize::new(0);
        let (entered, running) = sync_channel(1);
        let (release, blocked) = sync_channel(1);
        let (wake, awake) = sync_channel(1);
        let task = PreviewTask::start_timed(
            &JOBS,
            None,
            move |stop| {
                entered.send(stop).unwrap();
                blocked.recv().unwrap();
                Ok(())
            },
            move || wake.send(()).unwrap(),
            || OPEN,
        )
        .unwrap();
        let stop = running.recv().unwrap();
        assert!(!stop.load(Ordering::Acquire));
        drop(task);
        assert!(stop.load(Ordering::Acquire));
        release.send(()).unwrap();
        awake.recv().unwrap();
    }

    #[test]
    fn timely_result_survives_until_polled() {
        static JOBS: AtomicUsize = AtomicUsize::new(0);
        let (wake, awake) = sync_channel(1);
        let task = PreviewTask::start_timed(&JOBS, None, |stop| Ok(!stop.load(Ordering::Acquire)), move || wake.send(()).unwrap(), || OPEN).unwrap();
        awake.recv().unwrap();
        assert_eq!(task.poll(), Some(Ok(true)));
    }

    #[test]
    fn package_timeouts_block_only_the_reviewed_member_until_reset() {
        static JOBS: AtomicUsize = AtomicUsize::new(0);
        let digest = "42".repeat(32);
        for _ in 0..2 {
            let (wake, awake) = sync_channel(1);
            let task =
                PreviewTask::start_timed(&JOBS, Some(Ticket::begin(&digest).unwrap()), |_| Ok(()), move || wake.send(()).unwrap(), || Duration::ZERO)
                    .unwrap();
            awake.recv().unwrap();
            assert!(task.poll().unwrap().is_err());
        }
        assert!(crate::health::activity(&digest).unwrap().paused());
        assert!(PreviewTask::start_reviewed(&digest, |_| Ok(()), || {}).is_err());
        assert!(crate::health::check(&"43".repeat(32)).is_ok());
        assert!(crate::health::allow_retry(&digest));
        assert_eq!(crate::health::activity(&digest), None);
    }

    #[test]
    fn unwinding_a_linked_grant_is_a_failure_and_slot_pressure_is_a_refusal() {
        static JOBS: AtomicUsize = AtomicUsize::new(0);
        let digest = "af".repeat(32);
        let mut review = crate::Review::default();
        review.import(include_bytes!("../../../examples/recipes/Aureole.craftplugin")).unwrap();
        let offer = review.offer_for(crate::Adapter::EffectLayerV17).unwrap();
        let grant = review.enable(&offer, ()).unwrap();
        let (wake, awake) = sync_channel(1);
        let task = PreviewTask::<()>::start_timed(
            &JOBS,
            Some(Ticket::begin(&digest).unwrap()),
            move |stop| {
                let _request = grant.cancellation().for_request(stop).unwrap();
                panic!("failure while holding a linked grant");
            },
            move || wake.send(()).unwrap(),
            || OPEN,
        )
        .unwrap();
        awake.recv().unwrap();
        assert!(task.poll().unwrap().is_err());
        let _first = PreviewSlot::acquire(&JOBS).unwrap();
        let _second = PreviewSlot::acquire(&JOBS).unwrap();
        assert!(PreviewTask::start_timed(&JOBS, Some(Ticket::begin(&digest).unwrap()), |_| Ok(()), || {}, || OPEN).is_err());
        let a = crate::health::activity(&digest).unwrap();
        assert_eq!((a.failed, a.refused, a.cancelled, a.pending), (1, 1, 0, 0));
        assert!(!a.paused());
    }
}
