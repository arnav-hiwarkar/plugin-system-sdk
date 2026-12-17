//! Offline, channel-linked attenuation for reviewed interleaved PCM.
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

pub const LATENCY_FRAMES: usize = 0;
const MAX_BANDS: usize = 32;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spectrum {
    pub hum: Option<Hum>,
    pub noise_print: Option<NoisePrint>,
    #[serde(default)]
    pub bands: Vec<Band>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hum {
    pub hz: f32,
    /// Includes the fundamental.
    pub harmonics: u8,
    pub reduction_db: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoisePrint {
    /// Half-open interval relative to the start of the supplied audio.
    pub start_ms: u32,
    pub end_ms: u32,
    pub reduction_db: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Band {
    pub low_hz: f32,
    pub high_hz: f32,
    pub reduction_db: f32,
}

impl Default for Spectrum {
    fn default() -> Self {
        Self { hum: Some(Hum { hz: 50.0, harmonics: 3, reduction_db: 18.0 }), noise_print: None, bands: Vec::new() }
    }
}

fn valid_db(db: f32) -> bool {
    db > 0.0 && db <= 60.0
}

fn gain(db: f32) -> f64 {
    10.0_f64.powf(-f64::from(db) / 20.0)
}

impl Spectrum {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.hum.is_none() && self.noise_print.is_none() && self.bands.is_empty() {
            return Err("Select hum, a noise print or a frequency band.");
        }
        if let Some(h) = self.hum
            && (!(40.0..=70.0).contains(&h.hz) || !(1..=16).contains(&h.harmonics) || !valid_db(h.reduction_db))
        {
            return Err("Invalid hum frequency, harmonic count or reduction.");
        }
        if let Some(p) = self.noise_print
            && (p.end_ms <= p.start_ms || p.end_ms - p.start_ms > 30_000 || !valid_db(p.reduction_db))
        {
            return Err("Select a noise print of up to 30 seconds and a reduction.");
        }
        if self.bands.len() > MAX_BANDS
            || self.bands.iter().any(|b| !(0.0 <= b.low_hz && b.low_hz < b.high_hz && b.high_hz <= 96000.0 && valid_db(b.reduction_db)))
        {
            return Err("Expected up to 32 ordered frequency intervals with valid reduction.");
        }
        Ok(())
    }

    /// Whole-buffer render. A true callback discards all work, leaving the input intact.
    pub fn render(&self, samples: &[f32], sample_rate: u32, channels: usize, mut cancelled: impl FnMut() -> bool) -> Result<Vec<f32>, &'static str> {
        self.validate()?;
        if !(8000..=192000).contains(&sample_rate)
            || !(1..=8).contains(&channels)
            || samples.is_empty()
            || samples.len() > crate::audio::MAX_SAMPLES
            || !samples.len().is_multiple_of(channels)
        {
            return Err("Expected complete interleaved PCM frames within the spectrum budget.");
        }
        if self.bands.iter().any(|b| b.high_hz > sample_rate as f32 * 0.5) {
            return Err("A selected band exceeds the Nyquist frequency.");
        }
        for block in samples.chunks(8192) {
            check(&mut cancelled)?;
            if !block.iter().all(|s| s.is_finite()) {
                return Err("Spectrum input contains a non-finite sample.");
            }
        }
        let frames = samples.len() / channels;
        let n = (sample_rate as usize).div_ceil(8).next_power_of_two();
        let hop = n / 4;
        let mut bank = Bank::new(n, channels);
        let mut noise = vec![0.0; n / 2 + 1];
        let mut floor = 1.0;
        if let Some(p) = self.noise_print {
            let ticks = |ms: u32| u64::from(ms) * u64::from(sample_rate);
            if ticks(p.end_ms) > frames as u64 * 1000 {
                return Err("Noise print ends outside the supplied audio.");
            }
            let start = ticks(p.start_ms).div_ceil(1000) as usize;
            let end = ticks(p.end_ms).div_ceil(1000) as usize;
            if end - start < n {
                return Err("Noise print must contain at least one full analysis window.");
            }
            let last = end - n;
            let mut pos = start;
            let mut count = 0;
            loop {
                check(&mut cancelled)?;
                bank.analyse(samples, pos as isize);
                for (k, value) in noise.iter_mut().enumerate() {
                    *value += bank.power(k);
                }
                count += 1;
                if pos == last {
                    break;
                }
                pos = (pos + hop).min(last);
            }
            for value in &mut noise {
                *value /= f64::from(count);
            }
            floor = gain(p.reduction_db);
        }
        let mut mask = vec![1.0_f64; noise.len()];
        let bin = f64::from(sample_rate) / n as f64;
        let mut cut = |low: f64, high: f64, db| {
            let target = gain(db);
            for (k, v) in mask.iter_mut().enumerate() {
                let hz = k as f64 * bin;
                let distance = (hz - hz.clamp(low, high)).abs() / bin;
                let weight = (2.0 - distance).clamp(0.0, 1.0);
                *v = v.min(1.0 - weight * (1.0 - target));
            }
        };
        if let Some(h) = self.hum {
            for i in 1..=h.harmonics {
                let hz = f64::from(i) * f64::from(h.hz);
                cut(hz, hz, h.reduction_db);
            }
        }
        for b in &self.bands {
            cut(f64::from(b.low_hz), f64::from(b.high_hz), b.reduction_db);
        }
        let mut out = Vec::new();
        out.try_reserve_exact(samples.len()).map_err(|_| "Cannot allocate spectrum output.")?;
        let mut overlap = vec![0.0_f64; n * channels];
        for pos in (-(3 * hop as isize)..frames as isize).step_by(hop) {
            check(&mut cancelled)?;
            bank.analyse(samples, pos);
            for (k, &fixed) in mask.iter().enumerate() {
                let mut scale = fixed;
                if noise[k] > 0.0 {
                    let ratio = (bank.power(k) / noise[k]).max(1.0);
                    scale = scale.min(1.0 - (1.0 - floor) / ratio);
                }
                for lane in &mut bank.lanes {
                    let (re, im) = lane[k];
                    lane[k] = (re * scale, im * scale);
                    if k > 0 && k < n / 2 {
                        lane[n - k] = (re * scale, -im * scale);
                    }
                }
            }
            for (ch, lane) in bank.lanes.iter_mut().enumerate() {
                fft(lane, &bank.roots, true);
                for (i, &(re, _)) in lane.iter().enumerate() {
                    let frame = (pos + i as isize) as usize;
                    if frame < frames {
                        overlap[(frame % n) * channels + ch] += re * bank.window[i] / (1.5 * n as f64);
                    }
                }
            }
            if pos >= 0 {
                for frame in pos as usize..frames.min(pos as usize + hop) {
                    let offset = (frame % n) * channels;
                    for slot in &mut overlap[offset..offset + channels] {
                        let value = std::mem::take(slot) as f32;
                        if !value.is_finite() {
                            return Err("Spectrum output exceeded finite PCM range.");
                        }
                        out.push(value);
                    }
                }
            }
        }
        check(&mut cancelled)?;
        Ok(out)
    }
}

fn check(cancelled: &mut impl FnMut() -> bool) -> Result<(), &'static str> {
    if cancelled() { Err("Spectrum render cancelled.") } else { Ok(()) }
}

type Complex = (f64, f64);

struct Bank {
    window: Vec<f64>,
    roots: Vec<Complex>,
    lanes: Vec<Vec<Complex>>,
}

impl Bank {
    fn new(n: usize, channels: usize) -> Self {
        let angle = TAU / n as f64;
        Self {
            window: (0..n).map(|i| 0.5 - 0.5 * (angle * i as f64).cos()).collect(),
            roots: (0..n / 2).map(|k| (-angle * k as f64).sin_cos()).collect(),
            lanes: vec![vec![(0.0, 0.0); n]; channels],
        }
    }

    fn analyse(&mut self, samples: &[f32], pos: isize) {
        let channels = self.lanes.len();
        let frames = samples.len() / channels;
        for (ch, lane) in self.lanes.iter_mut().enumerate() {
            for (i, slot) in lane.iter_mut().enumerate() {
                let frame = (pos + i as isize) as usize;
                let sample = if frame < frames { samples[frame * channels + ch] } else { 0.0 };
                *slot = (f64::from(sample) * self.window[i], 0.0);
            }
            fft(lane, &self.roots, false);
        }
    }

    fn power(&self, k: usize) -> f64 {
        self.lanes
            .iter()
            .map(|lane| {
                let (re, im) = lane[k];
                re * re + im * im
            })
            .sum()
    }
}

fn fft(data: &mut [Complex], roots: &[Complex], inverse: bool) {
    let n = data.len();
    let shift = usize::BITS - n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> shift;
        if i < j {
            data.swap(i, j);
        }
    }
    let mut width = 2;
    while width <= n {
        let step = n / width;
        for block in data.chunks_exact_mut(width) {
            let (a, b) = block.split_at_mut(width / 2);
            for (k, (x, y)) in a.iter_mut().zip(b).enumerate() {
                let (sin, cos) = roots[k * step];
                let sin = if inverse { -sin } else { sin };
                let re = cos * y.0 - sin * y.1;
                let im = sin * y.0 + cos * y.1;
                *y = (x.0 - re, x.1 - im);
                *x = (x.0 + re, x.1 + im);
            }
        }
        width *= 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(i: usize, hz: f64) -> f32 {
        (TAU * i as f64 * hz / 8000.0 + 0.71).sin() as f32
    }

    fn render(settings: &Spectrum, pcm: &[f32]) -> Vec<f32> {
        settings.render(pcm, 8000, 1, || false).unwrap()
    }

    #[test]
    fn hum_and_band_preserve_unselected_waveform_and_stereo_alignment() {
        let recipe = Spectrum { bands: vec![Band { low_hz: 790.0, high_hz: 815.0, reduction_db: 30.0 }], ..Spectrum::default() };
        let input: Vec<_> = (0..8013)
            .flat_map(|i| {
                let x = 0.2 * (tone(i, 50.0) + tone(i, 100.0) + tone(i, 800.0) + tone(i, 1350.0));
                [x, -0.5 * x]
            })
            .collect();
        let out = recipe.render(&input, 8000, 2, || false).unwrap();
        assert_eq!(out.len(), input.len());
        let mut error = 0.0;
        for (i, pair) in out.as_chunks::<2>().0.iter().enumerate() {
            assert!((pair[0] * 0.5 + pair[1]).abs() < 1e-6);
            if (1024..7000).contains(&i) {
                error += (pair[0] - 0.2 * tone(i, 1350.0)).powi(2);
            }
        }
        assert!((error / 5976.0).sqrt() < 0.05);
    }

    fn print(start_ms: u32, end_ms: u32) -> Spectrum {
        Spectrum { hum: None, noise_print: Some(NoisePrint { start_ms, end_ms, reduction_db: 24.0 }), bands: vec![] }
    }

    #[test]
    fn print_selection_controls_which_room_spectrum_is_removed() {
        let input: Vec<_> = (0..16000)
            .map(|i| {
                let a = 0.3 * tone(i, 250.0);
                let b = 0.3 * tone(i, 1000.0);
                if i < 4000 {
                    a
                } else if i < 8000 {
                    b
                } else {
                    a + b
                }
            })
            .collect();
        for (start, retained) in [(0, 1000.0), (500, 250.0)] {
            let out = render(&print(start, start + 500), &input);
            for (i, x) in out.iter().enumerate().take(14000).skip(10000) {
                assert!((*x - 0.3 * tone(i, retained)).abs() < 0.025);
            }
        }
    }

    #[test]
    fn silent_print_reconstructs_both_edges_and_nonintegral_hop_tail() {
        let mut input = vec![0.0; 4017];
        input[0] = 1.5;
        input[4016] = -0.7;
        let settings = print(150, 350);
        let out = render(&settings, &input);
        assert_eq!(out.len(), input.len());
        assert_eq!(out, render(&settings, &input));
        assert!(out.iter().zip(input).all(|(a, b)| (a - b).abs() < 1e-6));
        assert_eq!(render(&Spectrum::default(), &[0.0]), vec![0.0]);
    }

    #[test]
    fn rejects_bad_intervals_formats_and_samples() {
        let input = [0.0; 4000];
        for recipe in [print(0, 501), print(300, 300), print(0, 127), print(0, u32::MAX)] {
            assert!(recipe.render(&input, 8000, 1, || false).is_err());
        }
        let mut recipe = Spectrum::default();
        for (pcm, rate, channels) in [(&input[..], 8000, 0), (&input[..], 0, 1), (&input[..3], 8000, 2), (&[f32::NAN][..], 8000, 1)] {
            assert!(recipe.render(pcm, rate, channels, || false).is_err());
        }
        recipe.bands.push(Band { low_hz: 3000.0, high_hz: 4001.0, reduction_db: 6.0 });
        assert!(recipe.render(&input, 8000, 1, || false).is_err());
        recipe.bands[0].high_hz = f32::INFINITY;
        assert!(recipe.validate().is_err());
    }

    #[test]
    fn cancellation_never_returns_partial_pcm() {
        let input = [0.2; 8000];
        for stop in [3, 20] {
            let mut calls = 0;
            let result = print(0, 500).render(&input, 8000, 1, || {
                calls += 1;
                calls >= stop
            });
            assert_eq!(result.unwrap_err(), "Spectrum render cancelled.");
        }
    }
}
