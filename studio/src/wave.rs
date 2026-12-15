use craft_plugin_lab::dialogue::{Tracks, WINDOW};
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

const LIMIT: usize = 12 * 1024 * 1024;
const FORMAT: &str = "Choose a stereo 48 kHz PCM16 WAV with one microphone per channel.";

fn word(bytes: &[u8]) -> Result<usize, &'static str> {
    Ok(u32::from_le_bytes(bytes.try_into().map_err(|_| FORMAT)?) as usize)
}

fn pcm(bytes: &[u8]) -> Result<&[u8], &'static str> {
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || word(&bytes[4..8])? != bytes.len() - 8 || &bytes[8..12] != b"WAVE" {
        return Err(FORMAT);
    }
    let mut chunks = &bytes[12..];
    let mut format = false;
    let mut data = None;
    for _ in 0..1024 {
        if chunks.is_empty() {
            return data.ok_or(FORMAT);
        }
        let header = chunks.get(..8).ok_or(FORMAT)?;
        let len = word(&header[4..])?;
        let body = &chunks[8..];
        if len > body.len() {
            return Err("Incomplete WAV chunk.");
        }
        let payload = &body[..len];
        match &header[..4] {
            b"fmt " => {
                if format
                    || !(len == 16 || (len == 18 && payload[16..] == [0, 0]))
                    || payload[0..4] != [1, 0, 2, 0]
                    || word(&payload[4..8])? != 48000
                    || word(&payload[8..12])? != 192000
                    || payload[12..16] != [4, 0, 16, 0]
                {
                    return Err(FORMAT);
                }
                format = true;
            }
            b"data" => {
                if !format || data.is_some() || !len.is_multiple_of(4) {
                    return Err(FORMAT);
                }
                data = Some(payload);
            }
            _ => {}
        }
        chunks = body.get(len + len % 2..).ok_or("Incomplete WAV padding.")?;
    }
    Err("Too many WAV chunks.")
}

pub fn load(path: &Path, stop: &AtomicBool) -> Result<Tracks, String> {
    let bytes = craft_ext::bounded(path, LIMIT).map_err(|_| "Choose a WAV up to 12 MiB.")?;
    let data = pcm(&bytes)?;
    let frames = data.len() / 4;
    if !(5 * WINDOW..=600 * WINDOW).contains(&frames) {
        return Err("Choose between half a second and one minute of paired microphone audio.".into());
    }
    let whole = frames / WINDOW * WINDOW;
    let mut tracks = Tracks::new(whole)?;
    for block in data[..whole * 4].chunks(10 * WINDOW * 4) {
        if stop.load(Ordering::Relaxed) {
            return Err("Sample cancelled.".into());
        }
        tracks.append_pcm16(block)?;
    }
    Ok(tracks)
}
