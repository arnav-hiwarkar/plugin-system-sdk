//! Explicit local PCM16 conversion. Only audio is carried to the new file.
use super::Result;
use craft_ext::{bounded, sync_dir};
use craft_plugin_review::recipe::audio::{Chain, Format, MAX_SAMPLES, Pcm};
use std::{io::Write, path::Path};
use tempfile::NamedTempFile;

const MAX_WAV: usize = MAX_SAMPLES * 2 + 1024 * 1024;
const MAX_CHAIN: usize = 16 * 1024;

pub(crate) fn run(args: &[&str]) -> super::Result<()> {
    let [recipe, "--input", input, "--output", output] = args else {
        return Err("Usage: craft-ext audio <chain.json> --input <source.wav> --output <new.wav>".into());
    };
    let output = Path::new(output);
    if output.try_exists()? {
        return Err("Choose a new WAV output path.".into());
    }
    let chain: Chain = serde_json::from_slice(&bounded(Path::new(recipe), MAX_CHAIN)?)?;
    let mut wav = bounded(Path::new(input), MAX_WAV)?;
    convert(&chain, &mut wav, || true)?;

    let dir = output.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut temp = NamedTempFile::new_in(dir)?;
    temp.write_all(&wav)?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(output)?;
    sync_dir(dir)
}

fn word(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

fn format(bytes: &[u8]) -> Result<Format> {
    if bytes.len() != 16 || bytes[..2] != 1_u16.to_le_bytes() || bytes[14..] != 16_u16.to_le_bytes() {
        return Err("Use a standard 16-byte PCM16 format chunk.".into());
    }
    let rate = word(&bytes[4..8]);
    let channels = u16::from_le_bytes([bytes[2], bytes[3]]);
    let format = Format::new(rate, usize::from(channels))?;
    if bytes[12..14] != (channels * 2).to_le_bytes() || word(&bytes[8..12]) != rate * u32::from(channels) * 2 {
        return Err("Inconsistent PCM frame size or byte rate.".into());
    }
    Ok(format)
}

// Return offsets so decoding can reuse the source allocation for a clean WAV.
fn chunks(wav: &[u8]) -> Result<(usize, std::ops::Range<usize>)> {
    if wav.len() < 12 || wav.len() > MAX_WAV || &wav[..4] != b"RIFF" || &wav[8..12] != b"WAVE" || word(&wav[4..8]) as usize != wav.len() - 8 {
        return Err("Expected a complete little-endian RIFF/WAVE file.".into());
    }
    let mut fmt = None;
    let mut data = None;
    let mut offset = 12;
    let mut count = 0;
    while offset < wav.len() {
        count += 1;
        if count > 1024 || wav.len() - offset < 8 {
            return Err("Too many WAV chunks or incomplete header.".into());
        }
        let tag = &wav[offset..offset + 4];
        let size = word(&wav[offset + 4..offset + 8]) as usize;
        offset += 8;
        if size > wav.len() - offset {
            return Err("Truncated WAV chunk.".into());
        }
        let end = offset + size;
        match tag {
            b"fmt " if fmt.is_none() && size == 16 => fmt = Some(offset),
            b"data" if fmt.is_some() && data.is_none() && size > 0 && size <= MAX_SAMPLES * 2 => data = Some(offset..end),
            b"fmt " | b"data" => return Err("Expected one PCM format followed by one nonempty bounded data chunk.".into()),
            _ => {}
        }
        offset = end + (size & 1);
        if offset > wav.len() {
            return Err("Missing WAV padding.".into());
        }
    }
    Ok((fmt.ok_or("Missing WAV format.")?, data.ok_or("Missing WAV data.")?))
}

fn convert(chain: &Chain, wav: &mut Vec<u8>, mut keep_going: impl FnMut() -> bool) -> Result<()> {
    let (fmt, data) = chunks(wav)?;
    let format = format(&wav[fmt..fmt + 16])?;
    if !data.len().is_multiple_of(format.channels() * 2) {
        return Err("Incomplete WAV frame.".into());
    }
    let mut processor = chain.prepare(format)?;
    let mut samples = [0.0_f32; 1024];
    for block in wav[data.clone()].chunks_mut(samples.len() * 2) {
        if !keep_going() {
            return Err("Audio render cancelled.".into());
        }
        let values = &mut samples[..block.len() / 2];
        for (value, b) in values.iter_mut().zip(block.as_chunks::<2>().0) {
            *value = f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0;
        }
        processor.process_block(&mut Pcm::new(format, values)?)?;
        for (bytes, &sample) in block.as_chunks_mut::<2>().0.iter_mut().zip(values.iter()) {
            // Rust float-to-integer casts saturate at the signed PCM endpoints.
            bytes.copy_from_slice(&((sample * 32768.0).round() as i16).to_le_bytes());
        }
    }
    if !keep_going() {
        return Err("Audio render cancelled.".into());
    }
    let len = data.len();
    wav.copy_within(fmt - 8..fmt + 16, 12);
    wav.copy_within(data, 44);
    wav[4..8].copy_from_slice(&(36 + len as u32).to_le_bytes());
    wav[36..40].copy_from_slice(b"data");
    wav[40..44].copy_from_slice(&(len as u32).to_le_bytes());
    wav.truncate(44 + len);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const RECIPE: &[u8] = include_bytes!("../../../examples/audio/voice.json");

    fn fixture() -> Vec<u8> {
        let mut wav = b"RIFF\0\0\0\0WAVEJUNK\x01\0\0\0x\0fmt \x10\0\0\0\x01\0\x01\0".to_vec();
        wav.extend(8000_u32.to_le_bytes());
        wav.extend(16000_u32.to_le_bytes());
        wav.extend(b"\x02\0\x10\0data\x06\0\0\0\0\x80\0\0\xff\x7f");
        let size = (wav.len() - 8) as u32;
        wav[4..8].copy_from_slice(&size.to_le_bytes());
        wav
    }

    #[test]
    fn identity_preserves_pcm_extremes_and_drops_metadata() {
        let mut wav = fixture();
        let chain = serde_json::from_str(r#"{"version":1,"stages":[{"Gain":{"db":0}}]}"#).unwrap();
        convert(&chain, &mut wav, || true).unwrap();
        let (_, data) = chunks(&wav).unwrap();
        assert_eq!(&wav[data], &fixture()[54..]);
        assert!(!wav.windows(4).any(|w| w == b"JUNK"));
    }

    #[test]
    fn bad_sizes_alignment_and_extra_data_fail() {
        let chain = serde_json::from_slice(RECIPE).unwrap();
        for index in [4, 16, 26, 38, 42, 50] {
            let mut wav = fixture();
            wav[index] = 0xff;
            assert!(convert(&chain, &mut wav, || true).is_err());
        }
        let mut wav = fixture();
        wav.extend(b"data\x02\0\0\0\0\0");
        let size = (wav.len() - 8) as u32;
        wav[4..8].copy_from_slice(&size.to_le_bytes());
        assert!(convert(&chain, &mut wav, || true).is_err());
    }

    #[test]
    fn example_writes_once_and_never_edits_source() {
        let dir = tempfile::tempdir().unwrap();
        let recipe = dir.path().join("voice.json");
        let input = dir.path().join("input.wav");
        let output = dir.path().join("output.wav");
        fs::write(&recipe, RECIPE).unwrap();
        fs::write(&input, fixture()).unwrap();
        let args = [recipe.to_str().unwrap(), "--input", input.to_str().unwrap(), "--output", output.to_str().unwrap()];
        run(&args).unwrap();
        assert!(run(&args).is_err());
        assert!(run(&[args[0], "--input", args[2], "--output", args[2]]).is_err());
        assert_eq!(fs::read(input).unwrap(), fixture());
        let result = fs::read(output).unwrap();
        let (_, data) = chunks(&result).unwrap();
        assert_ne!(&result[data], &fixture()[54..]);
    }

    #[test]
    fn rejects_unrecognized_recipe_fields() {
        assert!(serde_json::from_str::<Chain>(r#"{"version":1,"stages":[{"Gain":{"db":0,"extra":1}}]}"#).is_err());
    }
}
