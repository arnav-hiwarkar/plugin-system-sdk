//! Single private result. Native editors pass frozen inputs, a cancellation handle and a repaint callback.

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
        active
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| (n < 2).then_some(n + 1))
            .map(|_| Self(active))
            .map_err(|_| "Two previews are still running. Wait for one to finish and preview again.".to_string())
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
    interrupt: Option<Arc<AtomicBool>>,
}

impl<T> Drop for PreviewTask<T> {
    fn drop(&mut self) {
        self.interrupt();
    }
}

impl<T> PreviewTask<T> {
    /// Signal a superseded interruptible job while retaining the receiver for its final wake.
    /// The caller must still discard any previously queued result.
    pub fn interrupt(&self) {
        if let Some(signal) = &self.interrupt {
            signal.store(true, Ordering::Release);
        }
    }
}

impl<T: Send + 'static> PreviewTask<T> {
    /// Web hosts without threads perform the same work inline.
    pub fn start(work: impl FnOnce() -> Result<T, String> + Send + 'static, wake: impl FnOnce() + Send + 'static) -> Result<Self, String> {
        Self::launch(PreviewSlot::acquire(&ACTIVE)?, |_| work(), wake)
    }

    fn launch(
        slot: PreviewSlot,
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
        Ok(Self { result: rx, interrupt: None })
    }

    /// Bridge native decoders that take a stop flag. Dropping the task signals interruption
    /// without handing the decoder any access to the grant or its revocation state.
    /// Native jobs have a 30-second cooperative deadline. Expiry signals the worker and
    /// reports an error even if it keeps running. Web jobs still run inline without a timer.
    pub fn start_interruptible(
        work: impl FnOnce(Arc<AtomicBool>) -> Result<T, String> + Send + 'static,
        wake: impl FnOnce() + Send + 'static,
    ) -> Result<Self, String> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let started = Instant::now();
            Self::start_timed(&ACTIVE, work, wake, move || PREVIEW_LIMIT.saturating_sub(started.elapsed()))
        }
        #[cfg(target_arch = "wasm32")]
        {
            let signal = Arc::new(AtomicBool::new(false));
            let worker = signal.clone();
            let mut task = Self::start(move || work(worker), wake)?;
            task.interrupt = Some(signal);
            Ok(task)
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn start_timed(
        active: &'static AtomicUsize,
        work: impl FnOnce(Arc<AtomicBool>) -> Result<T, String> + Send + 'static,
        wake: impl FnOnce() + Send + 'static,
        remaining: impl FnMut() -> Duration + Send + 'static,
    ) -> Result<Self, String> {
        let signal = Arc::new(AtomicBool::new(false));
        let worker = signal.clone();
        let mut task = Self::launch(PreviewSlot::acquire(active)?, move |slot| supervise(slot, worker, work, remaining), wake)?;
        task.interrupt = Some(signal);
        Ok(task)
    }

    /// Take the result once, without blocking the UI. Remove the task on either terminal outcome.
    pub fn poll(&self) -> Option<Result<T, String>> {
        match self.result.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err("Preview worker stopped. Preview again.".into())),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn supervise<T: Send + 'static>(
    slot: &Arc<PreviewSlot>,
    signal: Arc<AtomicBool>,
    work: impl FnOnce(Arc<AtomicBool>) -> Result<T, String> + Send + 'static,
    mut remaining: impl FnMut() -> Duration,
) -> Result<T, String> {
    use std::sync::mpsc::RecvTimeoutError;

    let expired = || {
        signal.store(true, Ordering::Release);
        Err("Preview timed out. Try a smaller selection or preview again.".into())
    };
    if remaining().is_zero() {
        return expired();
    }
    let (tx, rx) = sync_channel(1);
    let lease = slot.clone();
    let worker = signal.clone();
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
        return expired();
    }
    match result {
        Ok(value) => value,
        Err(RecvTimeoutError::Timeout) => expired(),
        Err(RecvTimeoutError::Disconnected) => Err("Preview failed. No result was applied.".into()),
    }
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
        let task = PreviewTask::start_timed(&JOBS, |_| Ok(42), move || wake.send(()).unwrap(), move || budget.next().unwrap_or_default()).unwrap();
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
            move |stop| {
                entered.send(()).unwrap();
                blocked.recv().unwrap();
                Ok(stop.load(Ordering::Acquire))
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
        assert!(task.poll().unwrap().unwrap());
    }

    #[test]
    fn dropping_an_active_task_signals_the_worker() {
        static JOBS: AtomicUsize = AtomicUsize::new(0);
        let (entered, running) = sync_channel(1);
        let (release, blocked) = sync_channel(1);
        let (wake, awake) = sync_channel(1);
        let task = PreviewTask::start_timed(
            &JOBS,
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
        let task = PreviewTask::start_timed(&JOBS, |stop| Ok(!stop.load(Ordering::Acquire)), move || wake.send(()).unwrap(), || OPEN).unwrap();
        awake.recv().unwrap();
        assert_eq!(task.poll(), Some(Ok(true)));
    }
}
