//! Author-only RGB worker. Packages get a sampled table and never the source or module.
#![forbid(unsafe_code)]
#[path = "../support/limits.rs"]
mod limits;
#[path = "../support/process.rs"]
mod process;
mod program;

use craft_tile_preview::Kernel;
use program::{Program, SOURCE_LIMIT};
use std::{
    env, fs,
    io::{self, IsTerminal, Read, Write},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, &'static str>;
const EDGE: usize = 17;
#[derive(Clone, Copy, PartialEq)]
enum Domain {
    Grid,
    Curve,
}
impl Domain {
    fn side(self) -> usize {
        if self == Self::Grid { EDGE } else { 1 }
    }
    fn count(self) -> usize {
        EDGE * self.side() * self.side()
    }
    fn tag(self) -> &'static [u8; 8] {
        match self {
            Self::Grid => b"RGB17v01",
            Self::Curve => b"XYZ17v01",
        }
    }
    fn ready(self) -> &'static [u8; 8] {
        match self {
            Self::Grid => b"RGBready",
            Self::Curve => b"XYZready",
        }
    }
    fn arg(self) -> &'static str {
        match self {
            Self::Grid => "--rgb-worker",
            Self::Curve => "--curve-worker",
        }
    }
    fn len(self) -> usize {
        self.count() * 12 + self.tag().len()
    }
}

fn source(input: impl Read) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    input.take(SOURCE_LIMIT as u64 + 1).read_to_end(&mut bytes).map_err(|_| "Could not read RGB source.")?;
    if bytes.len() > SOURCE_LIMIT {
        return Err("Source exceeds 8 KiB.");
    }
    Ok(bytes)
}

fn worker(domain: Domain) -> Result<()> {
    limits::limit_worker()?;
    let mut ready = io::stdout().lock();
    ready.write_all(domain.ready()).and_then(|()| ready.flush()).map_err(|_| "Parent left.")?;
    drop(ready);
    let until = Instant::now() + Duration::from_secs(4);
    let program = Program::parse(&source(io::stdin().lock())?)?;
    let kernel = Kernel::compile(&program.encode()?).map_err(|_| "Could not prepare the RGB function.")?;
    let mut reply = Vec::with_capacity(domain.len());
    reply.extend(domain.tag());
    for z in 0..domain.side() {
        let axis = |i: usize| i as f32 / (EDGE - 1) as f32;
        let plane: Vec<_> = (0..EDGE * domain.side())
            .map(|i| match domain {
                Domain::Grid => [axis(i % EDGE), axis(i / EDGE), axis(z), 1.0],
                Domain::Curve => [axis(i), axis(i), axis(i), 1.0],
            })
            .collect();
        let pixels = kernel.preview(EDGE, domain.side(), || Instant::now() < until, || &plane).map_err(|_| "RGB plane refused.")?;
        for [r, g, b, _] in pixels {
            for v in [r, g, b] {
                if !(0.0..=1.0).contains(&v) {
                    return Err("Outputs must be finite and in range.");
                }
                reply.extend(v.to_le_bytes());
            }
        }
    }
    io::stdout().lock().write_all(&reply).map_err(|_| "Parent cancelled.")
}

fn transfer(domain: Domain, mut input: impl Write, mut output: impl Read, source: &[u8]) -> Result<Vec<u8>> {
    let mut header = [0; 8];
    if output.read_exact(&mut header).is_err() || &header != domain.ready() {
        return Err("RGB worker did not start under its OS sandbox and resource limits.");
    }
    input.write_all(source).map_err(|_| "RGB worker refused input.")?;
    drop(input);
    let mut reply = Vec::with_capacity(domain.len() + 1);
    output.take((domain.len() + 1) as u64).read_to_end(&mut reply).map_err(|_| "Lost RGB worker.")?;
    if reply.len() != domain.len() || !reply.starts_with(domain.tag()) {
        return Err("Incomplete RGB table. Check the program, limits and output range.");
    }
    Ok(reply)
}

fn bake(domain: Domain, source: &[u8], current: impl Fn() -> bool) -> Result<String> {
    let program = Program::parse(source)?;
    eprintln!("{} assignments per color on {} synthetic colors. No document access.", program.assignments(), domain.count());
    if !current() {
        return Err("Cancelled before starting.");
    }
    let until = Instant::now() + Duration::from_secs(5);
    let reply = thread::scope(|scope| -> Result<_> {
        let mut child = process::start(domain.arg())?;
        let input = child.0.stdin.take().ok_or("Missing input pipe.")?;
        let output = child.0.stdout.take().ok_or("Missing response pipe.")?;
        let (send, recv) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("rgb-transfer".into())
            .spawn_scoped(scope, move || {
                let _ = send.send(transfer(domain, input, output, source));
            })
            .map_err(|_| "Cannot start RGB transfer.")?;
        let mut result = None;
        let tick = Duration::from_millis(10);
        loop {
            if !current() {
                return Err("Cancelled. No table was published.");
            }
            if Instant::now() >= until {
                return Err("RGB deadline exceeded.");
            }
            if result.is_none() {
                match recv.recv_timeout(tick) {
                    Ok(data) => result = Some(data?),
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(mpsc::RecvTimeoutError::Disconnected) => return Err("RGB transfer stopped."),
                }
            }
            match child.0.try_wait().map_err(|_| "Cannot read RGB worker status.")? {
                Some(code) if code.success() => return result.ok_or("Missing table."),
                Some(_) => return Err("RGB worker failed."),
                None => thread::sleep(tick),
            }
        }
    })?;
    let curve = domain == Domain::Curve;
    let mut cube = if curve { String::from(r#"{"schema":"craft.samples.1","values":["#) } else { format!("LUT_3D_SIZE {EDGE}\n") };
    for (index, triplet) in reply[domain.tag().len()..].chunks_exact(12).enumerate() {
        if curve {
            if index > 0 {
                cube.push(',');
            }
            cube.push('[');
        }
        use std::fmt::Write as _;
        for (i, word) in triplet.chunks_exact(4).enumerate() {
            let v = f32::from_le_bytes(word.try_into().map_err(|_| "Incomplete sample.")?);
            if !(0.0..=1.0).contains(&v) {
                return Err("Worker returned an invalid sample.");
            }
            let end = match (curve, i == 2) {
                (true, true) => ']',
                (true, false) => ',',
                (false, true) => '\n',
                (false, false) => ' ',
            };
            let _ = write!(cube, "{v:?}{end}");
        }
    }
    if curve {
        cube.push_str("]}\n");
    }
    if current() && Instant::now() < until { Ok(cube) } else { Err("Cancelled or expired before adoption.") }
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if matches!(args.as_slice(),[arg] if arg=="--rgb-worker") {
        return worker(Domain::Grid);
    }
    if matches!(args.as_slice(),[arg] if arg=="--curve-worker") {
        return worker(Domain::Curve);
    }
    let [permission, path] = args.as_slice() else {
        return Err("Use --allow-generated-grid or --allow-generated-curve and one source.rgb");
    };
    let domain = match permission.to_str() {
        Some("--allow-generated-grid") => Domain::Grid,
        Some("--allow-generated-curve") => Domain::Curve,
        _ => return Err("Choose the 17³ color grid or the 17-point curve explicitly."),
    };
    let meta = fs::symlink_metadata(path).map_err(|_| "Cannot inspect source.")?;
    if !meta.is_file() || meta.len() > SOURCE_LIMIT as u64 {
        return Err("Select one regular RGB source up to 8192 bytes.");
    }
    let bytes = source(fs::File::open(path).map_err(|_| "Cannot open source.")?)?;
    let interactive = io::stdin().is_terminal();
    let (tx, rx) = mpsc::channel();
    if interactive {
        eprintln!("Press Enter to cancel.");
        thread::Builder::new()
            .name("rgb-cancel".into())
            .spawn(move || {
                let _ = io::stdin().lock().read_exact(&mut [0; 1]);
                let _ = tx.send(());
            })
            .map_err(|_| "Cannot start cancellation.")?;
    }
    let table = bake(domain, &bytes, || !interactive || matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)))?;
    io::stdout().lock().write_all(table.as_bytes()).map_err(|_| "Could not deliver the RGB table.")
}
