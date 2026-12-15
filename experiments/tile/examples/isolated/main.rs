//! Development host for exactly one embedded development module. Never linked by the package reader.
#![forbid(unsafe_code)]

mod wire;
use craft_tile_preview::{FramePlan, Kernel, Pixel, Sampling};
use std::{
    env,
    io::{self, IsTerminal, Read, Write},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};
use wire::{Frame, Result};

const FIXTURE: &[u8] = include_bytes!("../../target/wasm32-unknown-unknown/release/craft_tile_example.wasm");

const READY: &[u8; 8] = b"IRISok02";

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn limit_worker() -> Result<()> {
    use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
    let lower = |resource, ceiling: u64| {
        let previous = getrlimit(resource);
        let bound = Some([previous.current, previous.maximum].into_iter().flatten().fold(ceiling, u64::min));
        setrlimit(resource, Rlimit { current: bound, maximum: bound }).map_err(|_| "Worker limit unavailable.")
    };
    lower(Resource::Core, 0)?;
    lower(Resource::Cpu, 4)?;
    lower(Resource::Fsize, 0)?;
    lower(Resource::Nofile, 32)?;
    #[cfg(target_os = "linux")]
    lower(Resource::As, 512 * 1024 * 1024)?;
    Ok(())
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn limit_worker() -> Result<()> {
    Err("This host has no supported worker limits.")
}

#[derive(Clone, Copy)]
enum Demo {
    Iris,
    Relief,
}
impl Demo {
    fn plan(self, frame: Frame) -> Result<FramePlan> {
        let input = match self {
            Self::Iris => Sampling::Point,
            Self::Relief => Sampling::Stencil { radius: 1 },
        };
        FramePlan::new(frame.size, frame.phase, frame.controls, input).map_err(|_| "Frame exceeds the sample or tile budget.")
    }
    fn arg(self) -> &'static str {
        match self {
            Self::Iris => "--iris-worker",
            Self::Relief => "--relief-worker",
        }
    }
    fn ready(self) -> &'static [u8; 8] {
        match self {
            Self::Iris => READY,
            Self::Relief => b"EDGEok02",
        }
    }
}

fn worker(demo: Demo) -> Result<()> {
    limit_worker()?;
    let until = Instant::now() + Duration::from_secs(4);
    let kernel = Kernel::compile(FIXTURE).map_err(|_| "Fixture refused.")?;
    let mut output = io::stdout().lock();
    output.write_all(demo.ready()).and_then(|()| output.flush()).map_err(|_| "Parent left.")?;
    drop(output);
    let (frame, pixels) = Frame::receive(io::stdin().lock())?;
    let result = demo.plan(frame)?.render(&kernel, || Instant::now() < until, || &pixels).map_err(|_| "Frame refused.")?;
    wire::reply(frame, &result)
}

struct Active(Child);
impl Drop for Active {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn isolated<'a>(demo: Demo, frame: Frame, current: impl Fn() -> bool, source: impl FnOnce() -> &'a [Pixel]) -> Result<Vec<Pixel>> {
    static SLOT: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _slot = SLOT.try_lock().map_err(|_| "Worker already in use.")?;
    let plan = demo.plan(frame)?;
    eprintln!("Frame fuel ceiling {}", plan.fuel_limit());
    let count = frame.len()?;
    if !current() {
        return Err("Cancelled before source access.");
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    let process = Command::new(env::current_exe().map_err(|_| "Missing preview executable.")?)
        .arg(demo.arg())
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Cannot start preview worker.")?;
    thread::scope(|scope| {
        let mut child = Active(process);
        let stdin = child.0.stdin.take().ok_or("Missing input pipe.")?;
        let mut stdout = child.0.stdout.take().ok_or("Missing response pipe.")?;
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let (send, receive) = mpsc::sync_channel::<&[Pixel]>(1);
        let (tx, rx) = mpsc::sync_channel(1);
        if !current() {
            return Err("Cancelled before transfer.");
        }
        thread::Builder::new()
            .name("iris-pipes".into())
            .spawn_scoped(scope, move || {
                let mut header = [0; 8];
                if stdout.read_exact(&mut header).is_err() || &header != demo.ready() || ready_tx.send(()).is_err() {
                    return;
                }
                if let Ok(input) = receive.recv() {
                    let transfer = frame.send(stdin, input).and_then(|()| Frame::receive(stdout));
                    let _ = tx.send(transfer);
                }
            })
            .map_err(|_| "Cannot open transfer thread.")?;
        let tick = Duration::from_millis(10);
        loop {
            if !current() || Instant::now() >= deadline {
                return Err("Cancelled or expired during worker startup.");
            }
            match ready_rx.recv_timeout(tick) {
                Ok(()) => break,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return Err("Worker could not prepare the fixture under its limits."),
            }
        }
        if !current() || Instant::now() >= deadline {
            return Err("Cancelled or expired before reading pixels.");
        }
        let input = source();
        if input.len() != count || !current() || Instant::now() >= deadline {
            return Err("Source no longer available.");
        }
        send.send(input).map_err(|_| "Worker closed input.")?;
        drop(send);
        let mut proposal = None;
        loop {
            if !current() {
                return Err("Cancelled. Discarding the entire frame.");
            }
            if Instant::now() >= deadline {
                return Err("Preview deadline exceeded.");
            }
            if proposal.is_none() {
                match rx.recv_timeout(tick) {
                    Ok(reply) => {
                        let (stamp, pixels) = reply?;
                        if stamp != frame || pixels.len() != count || pixels.iter().zip(input).any(|(a, b)| a[3] != b[3]) {
                            return Err("Worker changed frame format or opacity.");
                        }
                        proposal = Some(pixels);
                    }
                    Err(RecvTimeoutError::Timeout) => continue,
                    Err(RecvTimeoutError::Disconnected) => return Err("Transfer lost."),
                }
            }
            match child.0.try_wait().map_err(|_| "Could not read worker status.")? {
                Some(status) if status.success() && current() && Instant::now() < deadline => return proposal.ok_or("Empty proposal."),
                Some(_) => return Err("Worker failed or preview stale."),
                None => thread::sleep(tick),
            }
        }
    })
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let [mode, phase, x, y, opening, depth] = args.as_slice() else {
        if args.as_slice() == ["--iris-worker"] {
            return worker(Demo::Iris);
        }
        if args.as_slice() == ["--relief-worker"] {
            return worker(Demo::Relief);
        }
        return Err("Use --preview-iris or --preview-relief followed by phase and four unit controls.");
    };
    let demo = match mode.as_str() {
        "--preview-iris" => Demo::Iris,
        "--preview-relief" => Demo::Relief,
        _ => return Err("Choose an embedded preview explicitly."),
    };
    let unit = |s: &str| s.parse::<f32>().map_err(|_| "Use a unit number.");
    let frame = Frame { size: [251, 159], phase: unit(phase)?, controls: [unit(x)?, unit(y)?, unit(opening)?, unit(depth)?] };
    let [w, h] = frame.size;
    let image: Vec<_> = (0..frame.len()?)
        .map(|i| {
            let x = (i % w as usize) as f32 / w as f32;
            let y = (i / w as usize) as f32 / h as f32;
            [0.12 + x * 0.8, 0.18 + y * 0.7, 0.84 - 0.55 * x, 1.0]
        })
        .collect();
    let (revoke, signal) = mpsc::channel();
    let interactive = io::stdin().is_terminal();
    if interactive {
        eprintln!("Press Enter to cancel the entire preview.");
        thread::Builder::new()
            .name("iris-cancel".into())
            .spawn(move || {
                let _ = io::Read::read_exact(&mut io::stdin().lock(), &mut [0u8; 1]);
                let _ = revoke.send(());
            })
            .map_err(|_| "Cannot start cancellation reader.")?;
    }
    let preview = isolated(demo, frame, || !interactive || matches!(signal.try_recv(), Err(mpsc::TryRecvError::Empty)), || &image)?;
    let mut out = io::BufWriter::new(io::stdout().lock());
    writeln!(out, "P6\n{w} {h}\n255").map_err(|_| "Cannot write preview.")?;
    for [r, g, b, _] in preview {
        out.write_all(&[r, g, b].map(|v| (255.0 * v.clamp(0.0, 1.0).sqrt()).round() as u8)).map_err(|_| "Cannot write preview.")?;
    }
    out.flush().map_err(|_| "Cannot flush preview.")
}
