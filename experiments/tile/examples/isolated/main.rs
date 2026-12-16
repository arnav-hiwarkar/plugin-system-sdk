//! Development host for exactly one embedded development module. Never linked by the package reader.
#![forbid(unsafe_code)]

mod wire;
use craft_tile_preview::{FramePlan, Kernel, Pixel, Sampling};
use std::{
    env,
    io::{self, IsTerminal, Read, Write},
    sync::mpsc::{self, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};
use wire::{Frame, Result};

const FIXTURE: &[u8] = include_bytes!("../../target/wasm32-unknown-unknown/release/craft_tile_example.wasm");
const REVIEWED: &[u8] = include_bytes!("../../target/reviewed-iris.wasm");

fn verified(bytes: &[u8]) -> Result<()> {
    if bytes.is_empty() || bytes.len() > 256 * 1024 || bytes != REVIEWED {
        return Err("Embedded guest differs from the reviewed build.");
    }
    Ok(())
}

const READY: &[u8; 8] = b"IRISok02";

#[path = "../../../../crates/craft-ext/src/bake/limits.rs"]
mod limits;
#[path = "../../../../crates/craft-ext/src/bake/process.rs"]
mod process;
use limits::limit_worker;

#[derive(Clone, Copy)]
enum Demo {
    Iris,
    Relief,
    Trail,
}
impl Demo {
    fn plan(self, frame: Frame) -> Result<FramePlan> {
        let input = match self {
            Self::Iris => Sampling::Point,
            Self::Relief => Sampling::Stencil { radius: 1 },
            Self::Trail => Sampling::Separable { radius: 3 },
        };
        FramePlan::new(frame.size, frame.phase, frame.controls, input).map_err(|_| "Frame exceeds the sample or tile budget.")
    }
    fn arg(self) -> &'static str {
        match self {
            Self::Iris => "--iris-worker",
            Self::Relief | Self::Trail => "--relief-worker",
        }
    }
    fn ready(self) -> &'static [u8; 8] {
        match self {
            Self::Iris => READY,
            Self::Relief => b"EDGEok02",
            Self::Trail => b"PAIRok03",
        }
    }
}

fn worker(demo: Demo) -> Result<()> {
    limit_worker()?;
    verified(FIXTURE)?;
    let demo = match demo {
        Demo::Iris => Demo::Iris,
        _ => {
            let mut tag = [0; 1];
            io::stdin().lock().read_exact(&mut tag).map_err(|_| "Missing neighborhood selection.")?;
            match tag {
                [1] => Demo::Relief,
                [2] => Demo::Trail,
                _ => return Err("Unknown neighborhood selection."),
            }
        }
    };
    let until = Instant::now() + Duration::from_secs(4);
    let kernel = Kernel::compile(FIXTURE).map_err(|_| "Fixture refused.")?;
    let mut output = io::stdout().lock();
    output.write_all(demo.ready()).and_then(|()| output.flush()).map_err(|_| "Parent left.")?;
    drop(output);
    let (frame, pixels) = Frame::receive(io::stdin().lock())?;
    let result = demo.plan(frame)?.render(&kernel, || Instant::now() < until, || &pixels).map_err(|_| "Frame refused.")?;
    wire::reply(frame, &result)
}

fn isolated<'a>(demo: Demo, frame: Frame, current: impl Fn() -> bool, source: impl FnOnce() -> &'a [Pixel]) -> Result<Vec<Pixel>> {
    static SLOT: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _slot = SLOT.try_lock().map_err(|_| "Worker already in use.")?;
    verified(FIXTURE)?;
    let plan = demo.plan(frame)?;
    eprintln!("Frame fuel ceiling {}", plan.fuel_limit());
    let count = frame.len()?;
    if !current() {
        return Err("Cancelled before source access.");
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    thread::scope(|scope| {
        let mut child = process::start(demo.arg())?;
        let mut stdin = child.0.stdin.take().ok_or("Missing input pipe.")?;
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
                let selection: &[u8] = match demo {
                    Demo::Iris => &[],
                    Demo::Relief => &[1],
                    Demo::Trail => &[2],
                };
                if stdin.write_all(selection).is_err() {
                    return;
                }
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
                Err(RecvTimeoutError::Disconnected) => return Err("Worker refused. Check OS confinement, fixture and resource limits."),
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
        return Err("Use --preview-iris, --preview-relief or --allow-synthetic-trail followed by phase and four unit controls.");
    };
    let demo = match mode.as_str() {
        "--preview-iris" => Demo::Iris,
        "--preview-relief" => Demo::Relief,
        "--allow-synthetic-trail" => Demo::Trail,
        _ => return Err("Choose an embedded preview explicitly."),
    };
    let unit = |s: &str| s.parse::<f32>().map_err(|_| "Use a unit number.");
    let size = if matches!(demo, Demo::Trail) { [181, 157] } else { [251, 159] };
    let frame = Frame { size, phase: unit(phase)?, controls: [unit(x)?, unit(y)?, unit(opening)?, unit(depth)?] };
    let [w, h] = frame.size;
    let image: Vec<_> = (0..frame.len()?)
        .map(|i| {
            if matches!(demo, Demo::Trail) {
                let (x, y) = (i % w as usize, i / w as usize);
                return if (x + 2 * y) % 29 < 2 || (x.abs_diff(58) + y.abs_diff(58)) < 7 {
                    [1.0, 0.84, 0.71, 1.0]
                } else {
                    [0.015, 0.025, 0.08, 1.0]
                };
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn require_exact_reviewed_build_and_live_permission() {
        verified(FIXTURE).unwrap();
        let mut altered = FIXTURE.to_vec();
        altered[0] ^= 1;
        assert!(verified(&altered).is_err());
        let frame = Frame { size: [1, 1], phase: 0.5, controls: [1.0; 4] };
        assert!(isolated(Demo::Trail, frame, || false, || panic!()).is_err());
    }

    #[test]
    fn crossing_both_seams_matches_a_whole_image_reference() {
        verified(FIXTURE).unwrap();
        let kernel = Kernel::compile(FIXTURE).unwrap();
        for (w, h) in [(1usize, 1usize), (1, 67), (65, 1), (181, 157)] {
            let frame = Frame { size: [w as u32, h as u32], phase: 0.75, controls: [1.0, 0.5, 1.0, 0.5] };
            let input: Vec<Pixel> = (0..w * h)
                .map(|i| {
                    let a = (i % 5) as f32 / 4.0;
                    [a * (i % 13) as f32, a * (i % 7) as f32, a * (i % 11) as f32, a]
                })
                .collect();
            let mut expected = input.clone();
            for (dx, dy) in [(3usize, 0usize), (0, 2)] {
                let prior = expected.clone();
                for (i, p) in expected.iter_mut().enumerate() {
                    let (x, y) = (i % w, i / w);
                    let left = prior[y.saturating_sub(dy) * w + x.saturating_sub(dx)];
                    let right = prior[(y + dy).min(h - 1) * w + (x + dx).min(w - 1)];
                    for (c, weight) in [0.75, 0.5, 0.25].into_iter().enumerate() {
                        let sample = left[c] * weight + right[c] * (1.0 - weight);
                        p[c] = ((p[c] + sample.max(p[c])) * 0.5).min(p[3] * 16.0);
                    }
                }
            }
            let actual = Demo::Trail.plan(frame).unwrap().render(&kernel, || true, || &input).unwrap();
            assert_eq!(actual, expected);
            if w * h > 1 {
                assert_ne!(actual, input);
            }
        }
    }
}
