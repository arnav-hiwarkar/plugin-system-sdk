//! Development host for exactly one embedded development module. Never linked by the package reader.
#![forbid(unsafe_code)]

mod sequence;
mod wire;
use craft_tile_preview::Pixel;
use std::{
    env,
    io::{self, IsTerminal, Read, Write},
    sync::mpsc::{self, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};
use wire::{Frame, Result};

mod reviewed;
use reviewed::Recipe;

#[path = "../../../../crates/craft-ext/src/bake/limits.rs"]
mod limits;
#[path = "../../../../crates/craft-ext/src/bake/process.rs"]
mod process;
use limits::limit_worker;

fn worker(demo: Recipe) -> Result<()> {
    limit_worker()?;
    let until = Instant::now() + Duration::from_secs(4);
    let demo = match demo {
        Recipe::Iris => Recipe::Iris,
        _ => {
            let mut tag = [0; 1];
            io::stdin().lock().read_exact(&mut tag).map_err(|_| "Missing neighborhood selection.")?;
            match tag[0] {
                sequence::TAG => Recipe::Sequence(sequence::Sequence::receive(io::stdin().lock())?),
                tag => Recipe::neighborhood(tag)?,
            }
        }
    }
    .review()?;
    let kernel = demo.compile()?;
    if Instant::now() >= until {
        return Err("Worker expired before readiness.");
    }
    let mut output = io::stdout().lock();
    output.write_all(demo.ready()).and_then(|()| output.write_all(demo.payload())).and_then(|()| output.flush()).map_err(|_| "Parent left.")?;
    drop(output);
    let (frame, pixels) = Frame::receive(io::stdin().lock())?;
    let result = demo.plan(frame)?.render(&kernel, || Instant::now() < until, || &pixels).map_err(|_| "Frame refused.")?;
    wire::reply(frame, &result)
}

fn isolated<'a>(demo: Recipe, frame: Frame, current: impl Fn() -> bool, source: impl FnOnce() -> &'a [Pixel]) -> Result<Vec<Pixel>> {
    static SLOT: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _slot = SLOT.try_lock().map_err(|_| "Worker already in use.")?;
    let demo = demo.review()?;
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
                if stdin.write_all(demo.selection()).and_then(|()| stdin.write_all(demo.payload())).is_err() {
                    return;
                }
                if !demo.accepts_ready(&mut stdout) || ready_tx.send(()).is_err() {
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

fn check_recovery() -> Result<()> {
    let frame = Frame { size: [65, 67], phase: 0.125, controls: [0.25, 1.0, 0.75, 0.8] };
    let image = vec![[0.8, 0.5, 0.2, 1.0]; frame.len()?];
    let revoked = std::cell::Cell::new(false);
    let recipe = Recipe::IrisRelief;
    let cancelled = isolated(
        recipe,
        frame,
        || !revoked.get(),
        || {
            revoked.set(true);
            &image
        },
    );
    if !revoked.get() || cancelled != Err("Source no longer available.") {
        return Err("Expected cancellation after worker readiness.");
    }
    let recovered = isolated(recipe, frame, || true, || &image)?;
    if recovered == image {
        return Err("Recovery produced no effect.");
    }
    eprintln!("Revoked after readiness and rendered a fresh synthetic frame.");
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.first().is_some_and(|s| s == "--allow-synthetic-sequence") {
        let sequence = sequence::Sequence::parse(&args[1..])?;
        return preview(Recipe::Sequence(sequence), sequence.frame()?);
    }
    let [mode, phase, x, y, opening, depth] = args.as_slice() else {
        if args.as_slice() == ["--iris-worker"] {
            return worker(Recipe::Iris);
        }
        if args.as_slice() == ["--relief-worker"] {
            return worker(Recipe::Relief);
        }
        if args.as_slice() == ["--check-synthetic-recovery"] {
            return check_recovery();
        }
        return Err("Select a synthetic preview followed by phase and four unit controls.");
    };
    let demo = match mode.as_str() {
        "--preview-iris" => Recipe::Iris,
        "--preview-relief" => Recipe::Relief,
        "--allow-synthetic-trail" => Recipe::Trail,
        "--allow-synthetic-iris-relief" => Recipe::IrisRelief,
        "--allow-synthetic-relief-iris" => Recipe::ReliefIris,
        _ => return Err("Choose an embedded preview explicitly."),
    };
    let unit = |s: &str| s.parse::<f32>().map_err(|_| "Use a unit number.");
    let size = match demo {
        Recipe::Iris | Recipe::Relief => [251, 159],
        _ => [181, 157],
    };
    let frame = Frame { size, phase: unit(phase)?, controls: [unit(x)?, unit(y)?, unit(opening)?, unit(depth)?] };
    preview(demo, frame)
}

fn preview(demo: Recipe, frame: Frame) -> Result<()> {
    let [w, h] = frame.size;
    let image: Vec<_> = (0..frame.len()?)
        .map(|i| {
            if !matches!(demo, Recipe::Iris | Recipe::Relief) {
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
    use craft_tile_preview::{FramePlan, Refusal, Sampling};
    use reviewed::{fixture, verified};

    #[test]
    fn require_exact_reviewed_build_and_live_permission() {
        verified(fixture()).unwrap();
        let mut altered = fixture().to_vec();
        altered[0] ^= 1;
        assert!(verified(&altered).is_err());
        let frame = Frame { size: [1, 1], phase: 0.5, controls: [1.0; 4] };
        assert!(isolated(Recipe::Trail, frame, || false, || panic!()).is_err());
    }

    #[test]
    fn crossing_both_seams_matches_a_whole_image_reference() {
        verified(fixture()).unwrap();
        let kernel = Recipe::Trail.review().unwrap().compile().unwrap();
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
            let actual = Recipe::Trail.review().unwrap().plan(frame).unwrap().render(&kernel, || true, || &input).unwrap();
            assert_eq!(actual, expected);
            if w * h > 1 {
                assert_ne!(actual, input);
            }
        }
    }

    #[test]
    fn recipes_have_distinct_handshakes_and_share_one_budget() {
        let frame = Frame { size: [210, 210], phase: 0.5, controls: [0.5; 4] };
        let mut replies = std::collections::HashSet::new();
        for recipe in [Recipe::Iris, Recipe::Relief, Recipe::Trail, Recipe::IrisRelief, Recipe::ReliefIris] {
            let guest = recipe.review().unwrap();
            assert!(replies.insert(guest.ready()));
            if let [tag] = guest.selection() {
                assert_eq!(Recipe::neighborhood(*tag), Ok(recipe));
            } else {
                assert_eq!(recipe, Recipe::Iris);
            }
            assert_eq!(guest.plan(frame).is_ok(), matches!(recipe, Recipe::Iris | Recipe::Relief));
        }
        assert!(Recipe::neighborhood(0).is_err());
        assert!(Recipe::neighborhood(5).is_err());
        let point = |size| FramePlan::new(size, 0.5, [0.5; 4], Sampling::Point).unwrap();
        assert!(point([3, 4]).then(point([4, 3])).is_err());
        assert!(point([1, 1]).then(point([1, 1])).unwrap().then(point([1, 1])).is_err());
    }

    #[test]
    fn cancel_at_second_pass_then_retry_in_both_orders() {
        use std::cell::Cell;
        let frame = Frame { size: [67, 65], phase: 0.125, controls: [0.28, 1.0, 0.7, 0.8] };
        let input: Vec<Pixel> = (0..frame.len().unwrap())
            .map(|i| {
                let a = (i % 5) as f32 / 4.0;
                [a * 0.8, a * 0.5, a * 0.2, a]
            })
            .collect();
        let kernel = Recipe::IrisRelief.review().unwrap().compile().unwrap();
        let iris = FramePlan::new(frame.size, 1.0, [0.5, 0.5, 0.28, 1.0], Sampling::Point).unwrap();
        let relief = FramePlan::new(frame.size, 0.125, [0.0, 0.7, 0.8, 0.65], Sampling::Stencil { radius: 1 }).unwrap();
        let mut results = Vec::new();
        for (recipe, first, second) in [(Recipe::IrisRelief, &iris, &relief), (Recipe::ReliefIris, &relief, &iris)] {
            let plan = recipe.review().unwrap().plan(frame).unwrap();
            assert_eq!(plan.fuel_limit(), first.fuel_limit() + second.fuel_limit());
            let polls = Cell::new(0_usize);
            let mid = first
                .render(
                    &kernel,
                    || {
                        polls.set(polls.get() + 1);
                        true
                    },
                    || &input,
                )
                .unwrap();
            let expected = second.render(&kernel, || true, || &mid).unwrap();
            let remaining = Cell::new(polls.get());
            let cancelled = plan.render(
                &kernel,
                || {
                    let n = remaining.get();
                    remaining.set(n.saturating_sub(1));
                    n > 1
                },
                || &input,
            );
            assert_eq!(cancelled, Err(Refusal::Stale));
            let retry = plan.render(&kernel, || true, || &input).unwrap();
            assert_eq!(retry, expected);
            assert_ne!(retry, mid);
            results.push(retry);
        }
        assert_ne!(results[0], results[1]);
    }
}
