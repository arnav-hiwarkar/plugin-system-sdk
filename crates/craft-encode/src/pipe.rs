use std::io::{self, Write};
use std::process::{Child, ChildStdin, ExitStatus};
use std::sync::{
    Arc, Condvar, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const STALL: Duration = Duration::from_secs(60);
const CHECK: Duration = Duration::from_millis(40);

#[derive(Default)]
enum Phase {
    #[default]
    Idle,
    Writing(Instant),
    Flushing(Instant),
    Stopped,
}

#[derive(Default)]
struct State {
    phase: Phase,
    cancel: Option<Arc<AtomicBool>>,
}

impl State {
    fn check(&self, now: Instant) -> io::Result<()> {
        if self.cancel.as_ref().is_some_and(|c| c.load(Ordering::Acquire)) || matches!(self.phase, Phase::Stopped) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "encoder cancelled"));
        }
        if let Phase::Writing(t) | Phase::Flushing(t) = self.phase
            && now.saturating_duration_since(t) >= STALL
        {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "encoder pipe stalled for 60 seconds"));
        }
        Ok(())
    }
}

type Shared = Arc<(Mutex<State>, Condvar)>;

struct Reap(Child);
impl Drop for Reap {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn supervise(mut owner: Reap, shared: Shared) -> io::Result<ExitStatus> {
    let (lock, changed) = &*shared;
    let mut state = lock.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    loop {
        state.check(Instant::now())?;
        let period = match state.phase {
            Phase::Flushing(_) => {
                if let Some(status) = owner.0.try_wait()? {
                    return Ok(status);
                }
                Duration::from_millis(3)
            }
            Phase::Idle if state.cancel.is_none() => {
                state = changed.wait(state).unwrap_or_else(std::sync::PoisonError::into_inner);
                continue;
            }
            _ => CHECK,
        };
        state = changed.wait_timeout(state, period).unwrap_or_else(std::sync::PoisonError::into_inner).0;
    }
}

/// Supervises one host-started encoder. A slow compositor never spends the pipe's time budget.
pub struct EncoderPipe {
    shared: Shared,
    task: Option<JoinHandle<io::Result<ExitStatus>>>,
    input: Option<ChildStdin>,
}

impl EncoderPipe {
    /// Remove the output stream for the packet reader before transferring the child here.
    pub fn new(child: Child) -> io::Result<Self> {
        let mut owner = Reap(child);
        let input = owner.0.stdin.take().ok_or_else(|| io::Error::other("encoder requires a pipe"))?;
        if owner.0.stdout.is_some() {
            return Err(io::Error::other("encoder output has no reader"));
        }
        let shared = Shared::default();
        let monitor = shared.clone();
        let task = thread::Builder::new().name("craft-encoder-watch".into()).spawn(move || supervise(owner, monitor))?;
        Ok(Self { shared, task: Some(task), input: Some(input) })
    }
    /// Attach the native job's stop signal. The supervising thread can break a blocked write.
    pub fn set_cancel(&mut self, cancel: Arc<AtomicBool>) {
        self.shared.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).cancel = Some(cancel);
        self.shared.1.notify_all();
    }
    fn begin(&self, phase: Phase) -> io::Result<()> {
        let mut state = self.shared.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        state.check(Instant::now())?;
        state.phase = phase;
        self.shared.1.notify_all();
        Ok(())
    }
    /// Write one complete picture in plane order.
    pub fn write(&mut self, planes: &[&[u8]]) -> io::Result<()> {
        self.begin(Phase::Writing(Instant::now()))?;
        let result = match self.input.as_mut() {
            Some(input) => planes.iter().try_for_each(|plane| input.write_all(plane)),
            None => return Err(io::Error::new(io::ErrorKind::BrokenPipe, "encoder closed")),
        };
        let active = self.begin(Phase::Idle);
        if result.is_err() || active.is_err() {
            self.stop();
            active?;
        }
        result
    }
    /// Close input and wait for final packets while the output reader continues to drain.
    pub fn finish(&mut self) -> io::Result<ExitStatus> {
        self.begin(Phase::Flushing(Instant::now()))?;
        drop(self.input.take());
        self.task.take().ok_or_else(|| io::Error::other("encoder closed"))?.join().map_err(|_| io::Error::other("encoder monitor failed"))?
    }
    /// Terminate and reap before joining a reader blocked on stdout.
    pub fn stop(&mut self) {
        if let Some(task) = self.task.take() {
            self.shared.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).phase = Phase::Stopped;
            self.shared.1.notify_all();
            drop(self.input.take());
            let _ = task.join();
        }
    }
}

impl Drop for EncoderPipe {
    fn drop(&mut self) {
        self.stop()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_in_flight_io_has_a_deadline() {
        let t = Instant::now();
        let mut s = State::default();
        assert!(s.check(t + STALL).is_ok());
        for phase in [Phase::Writing(t), Phase::Flushing(t)] {
            s.phase = phase;
            assert!(s.check(t + STALL - CHECK).is_ok());
            assert_eq!(s.check(t + STALL).unwrap_err().kind(), io::ErrorKind::TimedOut);
        }
        s.cancel = Some(Arc::new(AtomicBool::new(true)));
        assert_eq!(s.check(t).unwrap_err().kind(), io::ErrorKind::Interrupted);
    }
}

#[cfg(test)]
mod interruption {
    use super::*;
    use std::process::{Command, Stdio};
    #[test]
    fn stop_releases_a_writer_waiting_on_a_full_pipe() -> io::Result<()> {
        const MARKER: &str = "CRAFT_TEST_STOPPED_CONSUMER";
        if std::env::var(MARKER).as_deref() == Ok("1") && std::env::args().any(|s| s == "--exact") {
            loop {
                thread::park();
            }
        }
        let child = Command::new(std::env::current_exe()?)
            .env_clear()
            .env(MARKER, "1")
            .args(["--exact", "pipe::interruption::stop_releases_a_writer_waiting_on_a_full_pipe"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let mut pipe = EncoderPipe::new(child)?;
        let cancel = Arc::new(AtomicBool::new(false));
        pipe.set_cancel(cancel.clone());
        let shared = pipe.shared.clone();
        let writer = thread::spawn(move || pipe.write(&[&vec![0; 8 << 20]]));
        let lock = shared.0.lock().unwrap();
        let state = shared.1.wait_while(lock, |s| matches!(s.phase, Phase::Idle)).unwrap();
        cancel.store(true, Ordering::Release);
        drop(state);
        shared.1.notify_all();
        assert_eq!(writer.join().unwrap().unwrap_err().kind(), io::ErrorKind::Interrupted);
        Ok(())
    }
}
