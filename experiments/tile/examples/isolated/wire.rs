use craft_tile_preview::{Pixel, Window};
use std::io::{self, Read, Write};

const TAG: [u8; 8] = *b"IRISv002";
const LIMIT: u32 = craft_tile_preview::FramePlan::MAX_SIDE;
pub type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone, Copy, PartialEq)]
pub struct Frame {
    pub size: [u32; 2],
    pub phase: f32,
    pub controls: [f32; 4],
}

impl Frame {
    pub fn len(self) -> Result<usize> {
        if !self.size.iter().all(|&n| (1..=LIMIT).contains(&n)) || !self.window([0, 0]).valid() {
            return Err("Invalid dimensions, phase or controls.");
        }
        Ok((self.size[0] * self.size[1]) as usize)
    }
    pub fn window(self, origin: [u32; 2]) -> Window {
        Window {
            origin,
            extent: std::array::from_fn(|k| self.size[k].saturating_sub(origin[k]).min(64)),
            frame: self.size,
            phase: self.phase,
            controls: self.controls,
        }
    }

    pub fn send(self, mut out: impl Write, pixels: &[Pixel]) -> Result<()> {
        if self.len()? != pixels.len() {
            return Err("Wrong pixel count.");
        }
        let mut bytes = Vec::with_capacity(36 + 16 * self.size[0] as usize);
        bytes.extend(TAG);
        for n in self.size {
            bytes.extend(n.to_le_bytes());
        }
        for n in std::iter::once(self.phase).chain(self.controls) {
            bytes.extend(n.to_le_bytes());
        }
        for line in pixels.chunks_exact(self.size[0] as usize) {
            for &pixel in line {
                let a = pixel[3];
                if !(0.0..=1.0).contains(&a) || !pixel[..3].iter().all(|v| (0.0..=16.0 * a).contains(v)) {
                    return Err("Invalid premultiplied color.");
                }
                for channel in pixel {
                    bytes.extend(channel.to_le_bytes());
                }
            }
            out.write_all(&bytes).map_err(|_| "Incomplete message.")?;
            bytes.clear();
        }
        out.flush().map_err(|_| "Incomplete message.")
    }

    pub fn receive(mut input: impl Read) -> Result<(Self, Vec<Pixel>)> {
        let mut header = [0; 36];
        input.read_exact(&mut header).map_err(|_| "Missing header.")?;
        if header[..8] != TAG {
            return Err("Wrong protocol.");
        }
        let mut words = header[8..].as_chunks::<4>().0.iter().copied().map(u32::from_le_bytes);
        let mut word = || words.next().ok_or("Missing word.");
        let size = [word()?, word()?];
        let phase = f32::from_bits(word()?);
        let mut controls = [0.0; 4];
        for n in &mut controls {
            *n = f32::from_bits(word()?);
        }
        let frame = Self { size, phase, controls };
        let mut pixels = vec![[0.0; 4]; frame.len()?];
        let mut row = [0u8; LIMIT as usize * 16];
        let width = size[0] as usize;
        for line in pixels.chunks_exact_mut(width) {
            let bytes = &mut row[..width * 16];
            input.read_exact(bytes).map_err(|_| "Truncated image.")?;
            for (out, src) in line.as_flattened_mut().iter_mut().zip(bytes.as_chunks::<4>().0) {
                *out = f32::from_le_bytes(*src);
            }
            for p in line {
                if !(0.0..=1.0).contains(&p[3]) || !p[..3].iter().all(|v| (0.0..=16.0 * p[3]).contains(v)) {
                    return Err("Invalid result color.");
                }
            }
        }
        if !matches!(input.read(&mut [0u8; 1]), Ok(0)) {
            return Err("Unexpected data after frame.");
        }
        Ok((frame, pixels))
    }
}

pub fn reply(frame: Frame, pixels: &[Pixel]) -> Result<()> {
    frame.send(io::stdout().lock(), pixels)
}
