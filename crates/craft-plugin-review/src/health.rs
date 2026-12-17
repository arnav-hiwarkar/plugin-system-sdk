//! Bounded, process-local preview activity. No paths, user data, grants or error text.
use std::sync::Mutex;

const MAX_RECORDS: usize = 128;
const PAUSED: &str = "Previews paused after repeated timeouts or worker failures. Select this build in the local library to allow another attempt.";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Activity {
    pub pending: u32,
    pub completed: u32,
    pub cancelled: u32,
    pub refused: u32,
    pub timed_out: u32,
    pub failed: u32,
}

impl Activity {
    pub fn paused(self) -> bool {
        self.failed.saturating_add(self.timed_out) >= 2
    }
}

#[derive(Default)]
struct History(Vec<(String, Activity)>);

impl History {
    fn lookup(&self, digest: &str) -> Option<Activity> {
        self.0.iter().find(|(id, _)| id == digest).map(|(_, v)| *v)
    }

    fn begin(&mut self, digest: &str) -> Result<(), String> {
        let mut entry = if let Some(i) = self.0.iter().position(|(id, _)| id == digest) {
            if self.0[i].1.paused() {
                return Err(PAUSED.into());
            }
            self.0.remove(i)
        } else {
            if self.0.len() == MAX_RECORDS {
                let i = self
                    .0
                    .iter()
                    .position(|(_, a)| a.pending == 0 && !a.paused())
                    .ok_or("Preview history is full. Review paused packages in the local library.")?;
                self.0.remove(i);
            }
            (digest.to_owned(), Activity::default())
        };
        entry.1.pending += 1;
        self.0.push(entry);
        Ok(())
    }

    fn end(&mut self, digest: &str, outcome: Outcome) {
        let Some((_, a)) = self.0.iter_mut().find(|(id, _)| id == digest) else { return };
        a.pending = a.pending.saturating_sub(1);
        let count = match outcome {
            Outcome::Complete => &mut a.completed,
            Outcome::Cancelled => &mut a.cancelled,
            Outcome::Refused => &mut a.refused,
            Outcome::Timeout => &mut a.timed_out,
            Outcome::Failed => &mut a.failed,
        };
        *count = count.saturating_add(1);
    }

    fn recover(&mut self, digest: &str) -> bool {
        let Some(index) = self.0.iter().position(|(id, a)| id == digest && a.paused() && a.pending == 0) else { return false };
        self.0.remove(index);
        true
    }
}

static HISTORY: Mutex<History> = Mutex::new(History(Vec::new()));

fn history() -> std::sync::MutexGuard<'static, History> {
    HISTORY.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn activity(digest: &str) -> Option<Activity> {
    history().lookup(digest)
}

/// Use only on a deliberate recovery action. This cannot enable a package or start work.
pub fn allow_retry(digest: &str) -> bool {
    history().recover(digest)
}

pub(crate) fn check(digest: &str) -> Result<(), String> {
    if activity(digest).is_some_and(Activity::paused) {
        return Err(PAUSED.into());
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub(crate) enum Outcome {
    Complete,
    Cancelled,
    Refused,
    Timeout,
    Failed,
}

pub(crate) struct Ticket {
    digest: String,
    pub outcome: Outcome,
}

impl Ticket {
    pub fn begin(digest: &str) -> Result<Self, String> {
        if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()) {
            return Err("Choose a reviewed package build.".into());
        }
        history().begin(digest)?;
        Ok(Self { digest: digest.to_owned(), outcome: Outcome::Cancelled })
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        history().end(&self.digest, self.outcome);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_refusals_and_cancellations_never_pause_a_build() {
        let mut h = History::default();
        for result in [Outcome::Refused, Outcome::Cancelled, Outcome::Complete, Outcome::Timeout] {
            h.begin("a").unwrap();
            h.end("a", result);
        }
        assert!(!h.lookup("a").unwrap().paused());
        assert!(!h.recover("a"));
        h.begin("a").unwrap();
        h.begin("a").unwrap();
        h.end("a", Outcome::Failed);
        assert!(h.begin("a").is_err());
        assert!(!h.recover("a"));
        h.end("a", Outcome::Complete);
        assert!(h.lookup("a").unwrap().paused());
        h.begin("b").unwrap();
        assert!(h.recover("a"));
        h.begin("a").unwrap();
        assert_eq!(h.lookup("b").unwrap().pending, 1);
    }

    #[test]
    fn rotating_history_keeps_active_and_paused_entries() {
        let mut h = History::default();
        h.begin("active").unwrap();
        for _ in 0..2 {
            h.begin("paused").unwrap();
            h.end("paused", Outcome::Timeout);
        }
        for i in 0..MAX_RECORDS * 2 {
            let id = i.to_string();
            h.begin(&id).unwrap();
            h.end(&id, Outcome::Complete);
        }
        assert_eq!(h.0.len(), MAX_RECORDS);
        assert!(h.lookup("0").is_none());
        assert_eq!(h.lookup("active").unwrap().pending, 1);
        assert!(h.begin("paused").is_err());
    }
}
