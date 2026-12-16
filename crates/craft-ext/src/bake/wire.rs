use super::{
    Result, limits, process,
    program::{Program, SOURCE_LIMIT},
};
use std::{
    io::{self, Read, Write},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

const EDGE: usize = 17;
#[derive(Clone, Copy, PartialEq)]
pub enum Domain {
    Grid,
    Curve,
    Kernel,
}
impl Domain {
    fn dimensions(self) -> (usize, usize, usize) {
        match self {
            Self::Grid => (EDGE, EDGE, EDGE),
            Self::Curve => (EDGE, 1, 1),
            Self::Kernel => (3, 3, 1),
        }
    }
    pub fn count(self) -> usize {
        let (width, height, depth) = self.dimensions();
        width * height * depth
    }
    pub(super) fn plane(self, z: usize) -> Vec<[f32; 4]> {
        let (width, height, _) = self.dimensions();
        let axis = |i: usize| i as f32 / (width - 1) as f32;
        (0..width * height)
            .map(|i| match self {
                Self::Grid | Self::Kernel => [axis(i % width), axis(i / width), axis(z), 1.0],
                Self::Curve => [axis(i), axis(i), axis(i), 1.0],
            })
            .collect()
    }
    fn tag(self) -> &'static [u8; 8] {
        match self {
            Self::Grid => b"RGB17v01",
            Self::Curve => b"XYZ17v01",
            Self::Kernel => b"KRN03v01",
        }
    }
    fn ready(self) -> &'static [u8; 8] {
        match self {
            Self::Grid => b"RGBready",
            Self::Curve => b"XYZready",
            Self::Kernel => b"KRNready",
        }
    }
    fn arg(self) -> &'static str {
        match self {
            Self::Grid => "--rgb-worker",
            Self::Curve => "--curve-worker",
            Self::Kernel => "--kernel-worker",
        }
    }
    fn len(self) -> usize {
        self.count() * 12 + self.tag().len()
    }
}

pub fn source(input: impl Read) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    input.take(SOURCE_LIMIT as u64 + 1).read_to_end(&mut bytes).map_err(|_| "Could not read RGB source.")?;
    if bytes.len() > SOURCE_LIMIT {
        return Err("Source exceeds 8 KiB.");
    }
    Ok(bytes)
}

pub fn worker<K>(
    domain: Domain,
    prepare: impl FnOnce(Program) -> Result<K>,
    run: impl Fn(&K, usize, usize, &[[f32; 4]], Instant) -> Result<Vec<[f32; 4]>>,
) -> Result<()> {
    limits::limit_worker()?;
    let mut ready = io::stdout().lock();
    ready.write_all(domain.ready()).and_then(|()| ready.flush()).map_err(|_| "Parent left.")?;
    drop(ready);
    let until = Instant::now() + Duration::from_secs(4);
    let program = Program::parse(&source(io::stdin().lock())?)?;
    let kernel = prepare(program)?;
    let mut reply = Vec::with_capacity(domain.len());
    reply.extend(domain.tag());
    let (width, height, depth) = domain.dimensions();
    for z in 0..depth {
        let plane = domain.plane(z);
        let pixels = run(&kernel, width, height, &plane, until)?;
        if pixels.len() != plane.len() || Instant::now() >= until {
            return Err("Incomplete or expired plane.");
        }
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

pub(super) fn request<T>(domain: Domain, source: &[u8], current: impl Fn() -> bool, decode: impl FnOnce(&[u8]) -> Result<T>) -> Result<T> {
    static SLOT: std::sync::Mutex<()> = std::sync::Mutex::new(());
    Program::parse(source)?;
    if !current() {
        return Err("Cancelled before starting.");
    }
    let _slot = SLOT.try_lock().map_err(|_| "A synthetic sample request is still finishing.")?;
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
    let result = decode(&reply[domain.tag().len()..])?;
    if current() && Instant::now() < until { Ok(result) } else { Err("Cancelled or expired before adoption.") }
}

pub(super) fn sample(word: &[u8]) -> Result<f32> {
    let v = f32::from_le_bytes(word.try_into().map_err(|_| "Incomplete sample.")?);
    if !(0.0..=1.0).contains(&v) {
        return Err("Worker returned an invalid sample.");
    }
    Ok(v)
}

pub fn bake(domain: Domain, source: &[u8], current: impl Fn() -> bool) -> Result<String> {
    if domain == Domain::Kernel {
        return Err("A kernel requires an optical recipe.");
    }
    request(domain, source, current, |reply| {
        let curve = domain == Domain::Curve;
        let mut cube = if curve { String::from(r#"{"schema":"craft.samples.1","values":["#) } else { format!("LUT_3D_SIZE {EDGE}\n") };
        for (index, triplet) in reply.chunks_exact(12).enumerate() {
            if curve {
                if index > 0 {
                    cube.push(',');
                }
                cube.push('[');
            }
            use std::fmt::Write as _;
            for (i, word) in triplet.chunks_exact(4).enumerate() {
                let v = sample(word)?;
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
        Ok(cube)
    })
}
