//! Single private result. Native editors pass frozen inputs, a cancellation handle and a repaint callback.

use std::sync::mpsc::{Receiver, TryRecvError, sync_channel};

use std::sync::atomic::{AtomicUsize, Ordering};

static ACTIVE: AtomicUsize = AtomicUsize::new(0);

struct PreviewSlot;

impl PreviewSlot {
    fn acquire() -> Result<Self, String> {
        ACTIVE
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| (n < 2).then_some(n + 1))
            .map(|_| Self)
            .map_err(|_| "Two previews are still running. Wait for one to finish and preview again.".to_string())
    }
}

impl Drop for PreviewSlot {
    fn drop(&mut self) {
        ACTIVE.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Keep one in-flight task per dialog. Grant lifetime controls cancellation and each editor validates adoption.
pub struct PreviewTask<T>(Receiver<Result<T, String>>);

impl<T: Send + 'static> PreviewTask<T> {
    /// Web hosts without threads perform the same work inline.
    pub fn start(work: impl FnOnce() -> Result<T, String> + Send + 'static, wake: impl FnOnce() + Send + 'static) -> Result<Self, String> {
        let slot = PreviewSlot::acquire()?;
        let (tx, rx) = sync_channel(1);
        let run = move || {
            let result =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or_else(|_| Err("Preview failed. No result was applied.".into()));
            drop(slot);
            let _ = tx.send(result);
            wake();
        };
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::Builder::new().name("craft-preview".into()).spawn(run).map_err(|e| format!("Cannot start a preview. {e}"))?;
        #[cfg(target_arch = "wasm32")]
        run();
        Ok(Self(rx))
    }

    /// Take the result once, without blocking the UI. Remove the task on either terminal outcome.
    pub fn poll(&self) -> Option<Result<T, String>> {
        match self.0.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err("Preview worker stopped. Preview again.".into())),
        }
    }
}
