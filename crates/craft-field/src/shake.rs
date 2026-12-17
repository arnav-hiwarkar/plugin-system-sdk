//! ShakeCraft. Stateless motion in composition pixels, degrees and scale percent.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shake {
    pub seed: u32,
    pub frequency_hz: f64,
    pub translation_px: [f64; 2],
    pub rotation_deg: f64,
    pub zoom_percent: f64,
    pub margin_px: f64,
    pub attack_ms: u32,
    pub sustain_ms: u32,
    pub release_ms: u32,
    pub bed: f64,
    #[serde(default)]
    pub impulses: Vec<Impulse>,
    pub shutter_angle: f64,
    pub motion_blur_samples: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Impulse {
    pub start_ms: u32,
    pub rise_ms: u32,
    pub fall_ms: u32,
    pub gain: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key {
    pub time_ms: u32,
    pub offset_px: [f64; 2],
    pub rotation_deg: f64,
    pub scale_percent: f64,
}

/// Suggested composition settings. Applying these affects other blurred layers too.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blur {
    pub shutter_angle: f64,
    pub shutter_phase: f64,
    pub motion_blur_samples: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub keys: Vec<Key>,
    pub blur: Blur,
}

pub const MAX_KEYS: usize = 8192;

impl Shake {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !(0.1..=40.0).contains(&self.frequency_hz)
            || !self.translation_px.iter().all(|x| (0.0..=4096.0).contains(x))
            || !(0.0..=45.0).contains(&self.rotation_deg)
            || !(0.0..=100.0).contains(&self.zoom_percent)
            || !(0.0..=512.0).contains(&self.margin_px)
            || !(0.0..=1.0).contains(&self.bed)
        {
            return Err("Check shake frequency, travel, rotation, zoom, margin and bed.");
        }
        if !(0.0..=360.0).contains(&self.shutter_angle) || !(2..=64).contains(&self.motion_blur_samples) {
            return Err("Use a shutter of 0–360 degrees and 2–64 samples.");
        }
        if self.attack_ms == 0 || self.release_ms == 0 || self.duration() > 120_000 {
            return Err("Use nonzero attack and release and at most 120 seconds total.");
        }
        if self.impulses.len() > 128 {
            return Err("Use at most 128 impulses.");
        }
        for hit in &self.impulses {
            if hit.rise_ms == 0
                || hit.fall_ms == 0
                || hit.start_ms.saturating_add(hit.rise_ms).saturating_add(hit.fall_ms) > self.duration()
                || !(0.0..=1.0).contains(&hit.gain)
            {
                return Err("Fit each impulse inside the shake with positive rise and fall and unit gain.");
            }
        }
        Ok(())
    }

    fn duration(&self) -> u32 {
        self.attack_ms.saturating_add(self.sustain_ms).saturating_add(self.release_ms)
    }

    // Bound both projections of the displaced viewport in source space.
    // |cos| <= 1 and |sin| <= sin(max angle) throughout linear interpolation.
    fn cover(&self, size: [u32; 2]) -> Result<f64, &'static str> {
        self.validate()?;
        if !size.iter().all(|v| (1..=65536).contains(v)) {
            return Err("Use a composition of 1–65536 pixels per side.");
        }
        let [w, h] = size.map(|v| f64::from(v) * 0.5);
        let [x, y] = self.translation_px.map(|v| v + self.margin_px);
        let s = self.rotation_deg.to_radians().sin();
        let scale = 100.0 * ((w + x + s * (h + y)) / w).max((h + y + s * (w + x)) / h);
        if scale + self.zoom_percent > 400.0 {
            return Err("Reduce travel, rotation or margin to keep scale within 400%.");
        }
        Ok(scale)
    }

    /// Random access for a preview, relative to the start of the shake.
    pub fn sample(&self, size: [u32; 2], time_ms: u32) -> Result<Key, &'static str> {
        let cover = self.cover(size)?;
        if time_ms > self.duration() {
            return Err("Sample inside the shake.");
        }
        Ok(self.at(time_ms, cover))
    }

    fn at(&self, time_ms: u32, cover: f64) -> Key {
        let mut gain = self.bed;
        for hit in &self.impulses {
            let peak = hit.start_ms + hit.rise_ms;
            gain +=
                hit.gain * ramp(time_ms.saturating_sub(hit.start_ms), hit.rise_ms) * ramp((peak + hit.fall_ms).saturating_sub(time_ms), hit.fall_ms);
        }
        gain = gain.min(1.0) * ramp(time_ms, self.attack_ms) * ramp(self.duration() - time_ms, self.release_ms);
        let phase = f64::from(time_ms) * self.frequency_hz / 1000.0;
        let wave = |channel| noise(self.seed, channel, phase);
        Key {
            time_ms,
            offset_px: [gain * self.translation_px[0] * wave(0), gain * self.translation_px[1] * wave(1)],
            rotation_deg: gain * self.rotation_deg * wave(2),
            scale_percent: cover + gain * self.zoom_percent * (0.5 + 0.5 * wave(3)),
        }
    }

    /// Include all envelope corners even between regular keys. No partial plan on error.
    pub fn bake(&self, size: [u32; 2], step_ms: u32, mut cancelled: impl FnMut() -> bool) -> Result<Plan, &'static str> {
        let cover = self.cover(size)?;
        let end = self.duration();
        if step_ms == 0 || end / step_ms >= MAX_KEYS as u32 {
            return Err("Choose a positive interval fitting 8192 keys.");
        }
        if f64::from(step_ms) * self.frequency_hz > 250.0 {
            return Err("Use at least four intervals per noise period.");
        }
        let mut times: Vec<_> = (0..=end).step_by(step_ms as usize).collect();
        times.extend([self.attack_ms, end - self.release_ms, end]);
        for hit in &self.impulses {
            let peak = hit.start_ms + hit.rise_ms;
            times.extend([hit.start_ms, peak, peak + hit.fall_ms]);
        }
        times.sort_unstable();
        times.dedup();
        if times.len() > MAX_KEYS {
            return Err("Envelope boundaries exceed the 8192 key limit.");
        }
        let mut keys = Vec::with_capacity(times.len());
        for time in times {
            if cancelled() {
                return Err("Shake bake cancelled.");
            }
            keys.push(self.at(time, cover));
        }
        if cancelled() {
            return Err("Shake bake cancelled.");
        }
        Ok(Plan {
            keys,
            blur: Blur { shutter_angle: self.shutter_angle, shutter_phase: -0.5 * self.shutter_angle, motion_blur_samples: self.motion_blur_samples },
        })
    }
}

fn smooth(x: f64) -> f64 {
    x * x * (3.0 - 2.0 * x)
}
fn ramp(elapsed: u32, duration: u32) -> f64 {
    smooth(f64::from(elapsed.min(duration)) / f64::from(duration))
}

// Separate lattice points per channel. SplitMix64 finalizer, no mutable RNG.
fn noise(seed: u32, channel: u64, phase: f64) -> f64 {
    let point = |index: u64| {
        let mut z = (u64::from(seed) << 32) | (index << 2) | channel;
        z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        f64::from(((z ^ (z >> 31)) >> 32) as u32) / f64::from(u32::MAX) * 2.0 - 1.0
    };
    let i = phase as u64;
    let a = point(i);
    (a + (point(i + 1) - a) * smooth(phase.fract())).clamp(-1.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recipe() -> Shake {
        Shake {
            seed: 2,
            frequency_hz: 8.0,
            translation_px: [21.0, 13.0],
            rotation_deg: 7.0,
            zoom_percent: 2.0,
            margin_px: 3.0,
            attack_ms: 100,
            sustain_ms: 800,
            release_ms: 100,
            bed: 1.0,
            impulses: vec![],
            shutter_angle: 180.0,
            motion_blur_samples: 16,
        }
    }

    const SIZE: [u32; 2] = [1920, 1080];

    #[test]
    fn random_access_matches_bake_and_envelope() {
        let mut r = recipe();
        let plan = r.bake(SIZE, 25, || false).unwrap();
        for key in plan.keys.iter().rev() {
            assert_eq!(*key, r.sample(SIZE, key.time_ms).unwrap());
        }
        let start = r.sample(SIZE, 0).unwrap();
        let end = r.sample(SIZE, 1000).unwrap();
        assert_eq!(start.offset_px, [0.0; 2]);
        assert_eq!(end, Key { time_ms: 1000, ..start });
        let half = r.sample(SIZE, 50).unwrap();
        r.attack_ms = 50;
        r.sustain_ms += 50;
        let full = r.sample(SIZE, 50).unwrap();
        assert_eq!(half.offset_px, full.offset_px.map(|x| x * 0.5));
        r.seed += 1;
        assert_ne!(full.offset_px, r.sample(SIZE, 50).unwrap().offset_px);
        assert_eq!(plan.blur.shutter_phase, -plan.blur.shutter_angle / 2.0);
    }

    #[test]
    fn overlapping_hits_saturate_and_keep_short_peak() {
        let mut r = recipe();
        let peak = r.sample(SIZE, 333).unwrap();
        r.bed = 0.0;
        r.impulses = vec![Impulse { start_ms: 331, rise_ms: 2, fall_ms: 5, gain: 0.7 }; 2];
        let keys = r.bake(SIZE, 20, || false).unwrap().keys;
        assert!(keys.windows(2).all(|p| p[0].time_ms < p[1].time_ms));
        assert!(keys.contains(&peak));
        for time in [331, 338] {
            assert!(keys.iter().any(|k| k.time_ms == time && k.offset_px == [0.0; 2]));
        }
    }

    #[test]
    fn inverse_transformed_margin_fits_at_and_between_keys() {
        let r = recipe();
        for size in [SIZE, [540, 1440]] {
            let [w, h] = size.map(|x| f64::from(x) / 2.0);
            let keys = r.bake(size, 25, || false).unwrap().keys;
            for pair in keys.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                for t in [0.0, 0.5, 1.0] {
                    let lerp = |x: f64, y: f64| x + t * (y - x);
                    let (s, c) = lerp(a.rotation_deg, b.rotation_deg).to_radians().sin_cos();
                    let scale = lerp(a.scale_percent, b.scale_percent) / 100.0;
                    for sx in [-1.0, 1.0] {
                        for sy in [-1.0, 1.0] {
                            let x = sx * (w + r.margin_px) - lerp(a.offset_px[0], b.offset_px[0]);
                            let y = sy * (h + r.margin_px) - lerp(a.offset_px[1], b.offset_px[1]);
                            assert!((c * x + s * y).abs() <= w * scale);
                            assert!((c * y - s * x).abs() <= h * scale);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn reject_invalid_or_excess_work_and_cancel_before_return() {
        let mut r = recipe();
        assert!(r.bake(SIZE, 0, || false).is_err());
        assert!(r.bake([1, 1], 20, || false).is_err());
        let n = r.bake(SIZE, 20, || false).unwrap().keys.len();
        for stop in [1, n / 2, n + 1] {
            let mut calls = 0;
            assert!(
                r.bake(SIZE, 20, || {
                    calls += 1;
                    calls == stop
                })
                .is_err()
            );
            assert_eq!(calls, stop);
        }
        r.sustain_ms = 9000;
        assert!(r.bake(SIZE, 1, || false).is_err());
        r.sustain_ms = u32::MAX;
        assert!(r.validate().is_err());
        r.sustain_ms = 800;
        r.impulses.push(Impulse { start_ms: u32::MAX, rise_ms: 1, fall_ms: 1, gain: 1.0 });
        assert!(r.validate().is_err());
        r.impulses.clear();
        r.rotation_deg = f64::NAN;
        assert!(r.validate().is_err());
    }
}
