//! Offline author profiling. The only input to the stack is a synthetic linear test frame.
use craft_plugin_review::{
    Adapter, Review,
    recipe::optics::{Primaries, Stack},
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};

#[derive(Serialize)]
pub struct Measurement {
    pub through_pass: usize,
    pub first_ms: f64,
    pub repeat_ms: f64,
    pub sha256_rgba_f32_le: String,
}

#[derive(Serialize)]
pub struct Report {
    pub id: String,
    pub digest: String,
    pub size: [usize; 2],
    pub one_plane_bytes: usize,
    pub input: &'static str,
    pub cumulative_cpu: Vec<Measurement>,
}

fn pixel(i: usize, w: usize, h: usize) -> [f32; 4] {
    let (x, y) = (i % w, i / w);
    if x == w / 2 && y == h / 2 {
        return [3.0, 1.0, 0.25, 1.0];
    }
    let a = if (x / 31 + y / 23) % 5 == 0 { 0.5 } else { 1.0 };
    [a * (x as f32 / w as f32), a * (y as f32 / h as f32), a * 0.075, a]
}

fn hash(pixels: &[[f32; 4]]) -> String {
    let mut sha = Sha256::new();
    let mut block = [0; 16384];
    for row in pixels.chunks(block.len() / 16) {
        let bytes = &mut block[..row.len() * 16];
        for (dst, channel) in bytes.chunks_exact_mut(4).zip(row.iter().flatten()) {
            dst.copy_from_slice(&channel.to_le_bytes());
        }
        sha.update(bytes);
    }
    use std::fmt::Write;
    let mut result = String::with_capacity(64);
    for byte in sha.finalize() {
        let _ = write!(result, "{byte:02x}");
    }
    result
}

/// Profile default controls on a private generated frame. The caller must request this
/// explicitly. Host documents, user media, device queues and external code are never used.
pub fn synthetic(bytes: &[u8], size: [usize; 2], stop: impl Fn() -> bool) -> Result<Report, String> {
    let [w, h] = size;
    Stack::admit(w, h)?;
    let mut review = Review::default();
    let status = review.import(bytes)?;
    let offer = review.offer_for(Adapter::EffectLayerV17)?;
    let grant = review.enable(&offer, size)?;
    let program = grant.program(&review, &size, &offer.defaults(), offer.settings)?;
    let stack = program.optics().ok_or("Choose a Grade package with an optical stack.")?;
    let mut cumulative_cpu = Vec::new();
    let token = grant.cancellation();
    let started = Instant::now();
    let stopped = || stop() || token.is_cancelled() || started.elapsed() >= Duration::from_secs(90);
    for count in 1..=stack.passes().len() {
        let prefix = stack.clone().preview_through(count)?;
        let sample = || -> Result<_, String> {
            if stopped() {
                return Err("Optical profile cancelled or timed out. Try a smaller frame.".into());
            }
            let now = Instant::now();
            let pixels = prefix.render(w, h, 1.0, Primaries::Rec709, |i| pixel(i, w, h), stopped)?;
            let elapsed = now.elapsed().as_secs_f64() * 1e3;
            Ok((elapsed, hash(&pixels)))
        };
        let (first_ms, sha256_rgba_f32_le) = sample()?;
        let (repeat_ms, repeat) = sample()?;
        if repeat != sha256_rgba_f32_le {
            return Err(format!("Output changed on repeat through pass {count}."));
        }
        cumulative_cpu.push(Measurement { through_pass: count, first_ms, repeat_ms, sha256_rgba_f32_le });
    }
    grant.finish(&review, &size)?;
    Ok(Report {
        id: status.id,
        digest: status.digest,
        size,
        one_plane_bytes: w * h * 16,
        input: "synthetic linear Rec.709, associated RGBA, defaults",
        cumulative_cpu,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reviewed_optical_defaults_repeat_and_cancel() {
        let draft = craft_plugin_review::Template::named("Aureole").unwrap().create("studio.example.profile").unwrap();
        let packed = draft.recipe().unwrap().pack().unwrap();
        let report = synthetic(&packed, [31, 17], || false).unwrap();
        assert_eq!(report.one_plane_bytes, 31 * 17 * 16);
        assert_eq!(report.cumulative_cpu.len(), 1);
        assert_eq!(report.cumulative_cpu[0].sha256_rgba_f32_le.len(), 64);
        assert!(synthetic(&packed, [31, 17], || true).is_err());
    }

    #[test]
    fn refuses_oversized_frame_before_import() {
        let error = synthetic(&[], [usize::MAX, 3], || false).err().unwrap();
        assert!(error.contains("4096"));
    }
}
