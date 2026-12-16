//! Desktop host video encoding. Only raw planes cross the pipe. The host owns the destination and mux.
mod pipe;
pub use pipe::EncoderPipe;
use std::io::{self, BufReader, Read};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

const MAX_PACKET: usize = 32 << 20;
const MAX_BATCH: usize = 96 << 20;
const MAX_DELAY: u64 = 256;

fn binary() -> Option<&'static str> {
    if std::env::var_os("CRAFT_SVT_AV1").as_deref() != Some(std::ffi::OsStr::new("1")) {
        return None;
    }
    let paths: &[&str] = if cfg!(target_os = "macos") {
        &["/opt/homebrew/bin/SvtAv1EncApp", "/usr/local/bin/SvtAv1EncApp"]
    } else if cfg!(target_os = "linux") {
        &["/usr/bin/SvtAv1EncApp", "/usr/local/bin/SvtAv1EncApp"]
    } else {
        &[]
    };
    paths.iter().copied().find(|p| std::path::Path::new(p).is_file())
}

/// The host opted in and has an installed SVT application. Startup errors still fail the export.
pub fn available() -> bool {
    binary().is_some()
}

/// Preset 8 retains screen-content tools. Preset 9 prioritizes throughput.
pub fn preset() -> io::Result<&'static str> {
    match std::env::var("CRAFT_SVT_PRESET") {
        Err(std::env::VarError::NotPresent) => Ok("9"),
        Ok(s) if s == "8" => Ok("8"),
        Ok(s) if s == "9" => Ok("9"),
        _ => Err(io::Error::new(io::ErrorKind::InvalidInput, "CRAFT_SVT_PRESET must be 8 (graphics) or 9 (fast)")),
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Rate {
    Kbps(u32),
    Crf(u8),
}

#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub width: u32,
    pub height: u32,
    pub fps_num: u32,
    pub fps_den: u32,
    pub depth: u8,
    pub rate: Rate,
    pub keyint: u32,
    pub color: [u8; 3],
    pub level: Option<u8>,
}

impl Config {
    fn bytes(self) -> io::Result<usize> {
        let Self { width: w, height: h, fps_num: n, fps_den: d, depth, keyint, rate, .. } = self;
        if !(64..=8192).contains(&w)
            || !(64..=4320).contains(&h)
            || (w | h) & 1 != 0
            || n == 0
            || d == 0
            || n > i32::MAX as u32
            || d > i32::MAX as u32
            || u64::from(n) > 240 * u64::from(d)
            || !matches!(depth, 8 | 10)
            || !(1..=10000).contains(&keyint)
            || !matches!(rate, Rate::Kbps(1..=100000) | Rate::Crf(1..=63))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "SVT-AV1 requires even 64×64 to 8192×4320, 8/10-bit 4:2:0, up to 240 fps, 1–100000 kbps or CRF 1–63 and key interval 1–10000",
            ));
        }
        Ok((w * h * 3 / 2) as usize * if depth == 10 { 2 } else { 1 })
    }
}

#[derive(Debug)]
pub struct Packet {
    pub data: Vec<u8>,
    pub key: bool,
}

#[derive(Default)]
struct Queue {
    packets: Vec<Packet>,
    bytes: usize,
}

fn invalid(reason: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("SVT-AV1: {reason}"))
}

fn parse(mut reader: impl Read, c: Config, queue: &Mutex<Queue>) -> io::Result<Vec<u8>> {
    let mut header = [0; 32];
    reader.read_exact(&mut header)?;
    if &header[..12] != b"DKIF\0\0\x20\0AV01" || header[12..14] != (c.width as u16).to_le_bytes() || header[14..16] != (c.height as u16).to_le_bytes()
    {
        return Err(invalid("unexpected IVF format or dimensions"));
    }
    let mut av1c = vec![];
    let mut count = 0u64;
    let mut frame = [0; 14];
    while reader.read(&mut frame[..1])? != 0 {
        reader.read_exact(&mut frame[1..])?;
        let size = u32::from_le_bytes([frame[0], frame[1], frame[2], frame[3]]) as usize;
        if !(3..=MAX_PACKET).contains(&size) || frame[4..12] != count.to_le_bytes() {
            return Err(invalid("invalid temporal unit size or timestamp"));
        }
        if frame[12..] != [0x12, 0] {
            return Err(invalid("missing temporal delimiter"));
        }
        let mut data = vec![0; size - 2];
        reader.read_exact(&mut data)?;
        let key = data[0] == 0x0a;
        if key {
            let len = usize::from(*data.get(1).ok_or_else(|| invalid("truncated sequence"))?);
            let seq = data.get(2..2 + len).filter(|b| (4..128).contains(&b.len())).ok_or_else(|| invalid("invalid sequence length"))?;
            if seq[0] & 0xfd != 0 || seq[1] >> 4 != 0 {
                return Err(invalid("expected one untimed Main operating point"));
            }
            let level = seq[3] >> 3;
            let tier = if level > 7 && seq[3] & 4 != 0 { 128 } else { 0 };
            if av1c.is_empty() {
                av1c.extend([0x81, level, tier | if c.depth == 10 { 0x4c } else { 0x0c }, 0]);
                av1c.extend_from_slice(&data[..2 + len]);
            } else if av1c[4..] != data[..2 + len] {
                return Err(invalid("sequence changed during export"));
            }
        } else if av1c.is_empty() {
            return Err(invalid("missing initial sequence header"));
        }
        let mut q = queue.lock().map_err(|_| invalid("reader interrupted"))?;
        if q.packets.len() >= MAX_DELAY as usize || q.bytes + data.len() > MAX_BATCH {
            return Err(invalid("packet backlog exceeded"));
        }
        q.bytes += data.len();
        q.packets.push(Packet { data, key });
        count += 1;
    }
    if count == 0 {
        return Err(invalid("no pictures"));
    }
    Ok(av1c)
}

/// A bounded encoder for one MP4 track. Drop cancels outstanding work and reaps the process.
pub struct Svt {
    pipe: EncoderPipe,
    task: Option<JoinHandle<io::Result<Vec<u8>>>>,
    queue: Arc<Mutex<Queue>>,
    config: Vec<u8>,
    bytes: usize,
    pending: u64,
}

impl Svt {
    pub fn new(c: Config) -> io::Result<Self> {
        let bytes = c.bytes()?;
        let app = binary().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "SVT-AV1 unavailable. Enable CRAFT_SVT_AV1=1 with SvtAv1EncApp installed or choose the built-in encoder.",
            )
        })?;
        let mut cmd = Command::new(app);
        cmd.env_clear().current_dir("/").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).args([
            "-i",
            "stdin",
            "-b",
            "stdout",
            "--progress",
            "0",
            "--lp",
            "2",
            "--preset",
            preset()?,
            "--passes",
            "1",
            "-w",
            &c.width.to_string(),
            "-h",
            &c.height.to_string(),
            "--input-depth",
            &c.depth.to_string(),
            "--fps-num",
            &c.fps_num.to_string(),
            "--fps-denom",
            &c.fps_den.to_string(),
            "--keyint",
            &c.keyint.to_string(),
            "--color-primaries",
            &c.color[0].to_string(),
            "--transfer-characteristics",
            &c.color[1].to_string(),
            "--matrix-coefficients",
            &c.color[2].to_string(),
            "--color-range",
            "0",
        ]);
        match c.rate {
            Rate::Kbps(k) => cmd.args(["--rc", "1", "--tbr", &k.to_string()]),
            Rate::Crf(q) => cmd.args(["--crf", &q.to_string()]),
        };
        if let Some(l) = c.level {
            cmd.args(["--level", &format!("{}.{}", l / 10, l % 10)]);
        }
        let mut child = cmd.spawn()?;
        let output = child.stdout.take();
        let pipe = EncoderPipe::new(child)?;
        let mut s =
            Self { pipe, task: None, queue: Arc::default(), config: vec![0x81, 0, if c.depth == 10 { 0x4c } else { 0x0c }, 0], bytes, pending: 0 };
        let stdout = output.ok_or_else(|| invalid("missing pipe"))?;
        let queue = s.queue.clone();
        s.task = Some(thread::Builder::new().name("craft-svt".into()).spawn(move || parse(BufReader::new(stdout), c, &queue))?);
        Ok(s)
    }
    /// Codec record to use for the track. Replace the provisional record after finish.
    pub fn av1c(&self) -> &[u8] {
        &self.config
    }
    fn drain(&mut self) -> io::Result<Vec<Packet>> {
        let batch = std::mem::take(&mut *self.queue.lock().map_err(|_| invalid("packet reader failed"))?);
        self.pending = self.pending.checked_sub(batch.packets.len() as u64).ok_or_else(|| invalid("unexpected output picture"))?;
        if self.pending > MAX_DELAY {
            return Err(invalid("too many delayed pictures"));
        }
        Ok(batch.packets)
    }
    pub fn send(&mut self, frame: Vec<u8>) -> io::Result<Vec<Packet>> {
        self.planes(&[&frame])
    }
    /// Write packed or separate Y, U and V planes without assembling a second picture.
    pub fn planes(&mut self, planes: &[&[u8]]) -> io::Result<Vec<Packet>> {
        if planes.iter().try_fold(0usize, |n, p| n.checked_add(p.len())) != Some(self.bytes) {
            return Err(invalid("wrong picture size"));
        }
        self.pipe.write(planes)?;
        self.pending += 1;
        self.drain()
    }
    /// Interrupt an active pipe when the editor stops this export.
    pub fn set_cancel(&mut self, cancel: Arc<std::sync::atomic::AtomicBool>) {
        self.pipe.set_cancel(cancel);
    }
    pub fn finish(&mut self) -> io::Result<Vec<Packet>> {
        let status = self.pipe.finish()?;
        let task = self.task.take().ok_or_else(|| invalid("stream closed"))?;
        let result = task.join().map_err(|_| invalid("packet reader panicked"))?;
        if !status.success() {
            return Err(invalid(&format!("encoding failed ({status})")));
        }
        self.config = result?;
        let tail = self.drain()?;
        if self.pending != 0 {
            return Err(invalid("output is missing pictures"));
        }
        Ok(tail)
    }
}

impl Drop for Svt {
    fn drop(&mut self) {
        self.pipe.stop();
        if let Some(t) = self.task.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn config() -> Config {
        Config { width: 320, height: 180, fps_num: 30000, fps_den: 1001, depth: 8, rate: Rate::Kbps(500), keyint: 12, color: [1, 1, 1], level: None }
    }
    #[test]
    fn rejects_bad_ranges_and_partial_packets() {
        for c in [Config { width: 321, ..config() }, Config { fps_den: 0, ..config() }, Config { rate: Rate::Crf(0), ..config() }] {
            assert!(c.bytes().is_err());
        }
        let mut data = b"DKIF\0\0\x20\0AV01\x40\x01\xb4\0".to_vec();
        data.resize(32, 0);
        data.extend(14u32.to_le_bytes());
        data.extend(0u64.to_le_bytes());
        data.extend([0x12, 0, 0x0a, 8, 2, 0, 0, 0]);
        assert!(parse(&data[..], config(), &Mutex::default()).is_err());
    }
    #[test]
    #[ignore = "requires host opt-in and local SVT-AV1"]
    fn installed_encoder_reaps_and_restarts_with_real_configuration() {
        for c in [config(), Config { depth: 10, rate: Rate::Crf(32), ..config() }] {
            let frame = vec![0u8; c.bytes().unwrap()];
            let mut abandoned = Svt::new(c).unwrap();
            abandoned.send(frame.clone()).unwrap();
            let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
            abandoned.set_cancel(cancel.clone());
            cancel.store(true, std::sync::atomic::Ordering::Release);
            assert_eq!(abandoned.finish().unwrap_err().kind(), io::ErrorKind::Interrupted);
            drop(abandoned);
            let mut enc = Svt::new(c).unwrap();
            assert!(enc.send(vec![0; 1]).is_err());
            let mut packets = Vec::new();
            for _ in 0..32 {
                packets.extend(enc.send(frame.clone()).unwrap());
            }
            packets.extend(enc.finish().unwrap());
            assert_eq!(packets.len(), 32);
            assert!(packets[0].key && packets.iter().skip(1).any(|p| p.key));
            assert!(enc.av1c().len() > 4);
            assert_eq!(enc.av1c()[2] & 64 != 0, c.depth == 10);
            assert!(enc.send(frame).is_err());
        }
    }
}
