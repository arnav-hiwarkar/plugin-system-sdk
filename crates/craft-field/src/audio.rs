//! Local DSP. Prepare once per stream, then pass complete interleaved frames.
use serde::{Deserialize, Serialize};

pub const MAX_STAGES: usize = 12;
pub const MAX_BLOCK_FRAMES: usize = 4096;
pub const MAX_SAMPLES: usize = 32 * 1024 * 1024;
const MAX_DELAY_SAMPLES: usize = 1_048_576;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    rate: u32,
    channels: usize,
}

impl Format {
    pub fn new(rate: u32, channels: usize) -> Result<Self, &'static str> {
        if !(8000..=192000).contains(&rate) || !(1..=2).contains(&channels) {
            return Err("Use mono or stereo PCM at 8000 to 192000 Hz.");
        }
        Ok(Self { rate, channels })
    }

    pub fn sample_rate(self) -> u32 {
        self.rate
    }
    pub fn channels(self) -> usize {
        self.channels
    }
}

/// Borrowed PCM with 1.0 representing positive full scale. Headroom is allowed.
pub struct Pcm<'a> {
    format: Format,
    samples: &'a mut [f32],
}

impl<'a> Pcm<'a> {
    pub fn new(format: Format, samples: &'a mut [f32]) -> Result<Self, &'static str> {
        if samples.is_empty() || samples.len() > MAX_SAMPLES || !samples.len().is_multiple_of(format.channels) {
            return Err("Expected complete PCM frames within the sample budget.");
        }
        if !samples.iter().all(|x| x.is_finite()) {
            return Err("PCM contains a non-finite sample.");
        }
        Ok(Self { format, samples })
    }

    pub fn frames(&self) -> usize {
        self.samples.len() / self.format.channels
    }
    pub fn samples(&self) -> &[f32] {
        self.samples
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Chain {
    pub version: u16,
    pub stages: Vec<Stage>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Stage {
    Gain { db: f32 },
    HighPass { hz: f32 },
    LowPass { hz: f32 },
    Compressor { threshold_db: f32, ratio: f32, attack_ms: f32, release_ms: f32 },
    Echo { delay_ms: f32, feedback: f32, mix: f32 },
    Clip { ceiling_db: f32 },
}

fn amplitude(db: f32) -> f64 {
    10.0_f64.powf(f64::from(db) / 20.0)
}

impl Chain {
    pub fn validate_for(&self, format: Format) -> Result<(), &'static str> {
        self.plan(format, false).map(|_| ())
    }

    pub fn prepare(&self, format: Format) -> Result<Processor, &'static str> {
        self.plan(format, true)
    }

    fn plan(&self, format: Format, allocate_history: bool) -> Result<Processor, &'static str> {
        if self.version != 1 || !(1..=MAX_STAGES).contains(&self.stages.len()) {
            return Err("Use audio version 1 with 1 to 12 stages.");
        }
        let rate = f64::from(format.rate);
        let smoothing = |ms: f32| -(-1000.0 / (rate * f64::from(ms))).exp_m1();
        let mut remaining = MAX_DELAY_SAMPLES;
        let mut stages = Vec::with_capacity(self.stages.len());
        for &stage in &self.stages {
            stages.push(match stage {
                Stage::Gain { db } if (-96.0..=24.0).contains(&db) => State::Gain(amplitude(db)),
                Stage::Clip { ceiling_db } if (-60.0..=0.0).contains(&ceiling_db) => State::Clip(amplitude(ceiling_db)),
                Stage::HighPass { hz } | Stage::LowPass { hz } if (1.0..rate / 2.0).contains(&f64::from(hz)) => {
                    let k = (std::f64::consts::PI * f64::from(hz) / rate).tan();
                    State::Filter { high: matches!(stage, Stage::HighPass { .. }), coeff: k / (1.0 + k), history: [0.0; 2] }
                }
                Stage::Compressor { threshold_db, ratio, attack_ms, release_ms }
                    if (-80.0..=0.0).contains(&threshold_db)
                        && (1.0..=40.0).contains(&ratio)
                        && (0.1..=500.0).contains(&attack_ms)
                        && (1.0..=5000.0).contains(&release_ms) =>
                {
                    State::Compressor {
                        threshold: amplitude(threshold_db),
                        exponent: 1.0 / f64::from(ratio) - 1.0,
                        attack: smoothing(attack_ms),
                        release: smoothing(release_ms),
                        gain: 1.0,
                    }
                }
                Stage::Echo { delay_ms, feedback, mix }
                    if (1.0..=2000.0).contains(&delay_ms) && (-0.95..=0.95).contains(&feedback) && (0.0..=1.0).contains(&mix) =>
                {
                    let len = (rate * f64::from(delay_ms) / 1000.0).round() as usize * format.channels;
                    remaining = remaining.checked_sub(len).ok_or("Reduce total echo time or sample rate.")?;
                    State::Echo {
                        line: if allocate_history { vec![0.0; len] } else { Vec::new() },
                        pos: 0,
                        feedback: feedback.into(),
                        mix: mix.into(),
                    }
                }
                _ => return Err("Check audio parameter ranges and keep filter frequencies below Nyquist."),
            });
        }
        Ok(Processor { format, stages })
    }

    /// Start from silence. Cancellation leaves the processed prefix in place.
    /// Discard the buffer on error if publication must be atomic.
    pub fn render(&self, pcm: &mut Pcm<'_>, mut keep_going: impl FnMut() -> bool) -> Result<(), &'static str> {
        if !keep_going() {
            return Err("Audio render cancelled.");
        }
        let mut processor = self.prepare(pcm.format)?;
        for block in pcm.samples.chunks_mut(256 * pcm.format.channels) {
            processor.process(block);
            if !keep_going() {
                return Err("Audio render cancelled.");
            }
        }
        Ok(())
    }
}

pub struct Processor {
    format: Format,
    stages: Vec<State>,
}

impl Processor {
    /// Rejected blocks leave both samples and stream state unchanged.
    pub fn process_block(&mut self, pcm: &mut Pcm<'_>) -> Result<(), &'static str> {
        if pcm.format != self.format || pcm.frames() > MAX_BLOCK_FRAMES {
            return Err("Match the prepared format and use at most 4096 frames per block.");
        }
        self.process(pcm.samples);
        Ok(())
    }

    fn process(&mut self, samples: &mut [f32]) {
        for frame in samples.chunks_exact_mut(self.format.channels) {
            let mut pair = [0.0; 2];
            let values = &mut pair[..frame.len()];
            for (x, sample) in values.iter_mut().zip(frame.iter()) {
                *x = f64::from(*sample);
            }
            for stage in &mut self.stages {
                stage.apply(values);
            }
            for (sample, &x) in frame.iter_mut().zip(values.iter()) {
                *sample = x.clamp(f64::from(f32::MIN), f64::from(f32::MAX)) as f32;
            }
        }
    }

    /// Clear between clips. This touches every delay sample.
    pub fn reset(&mut self) {
        for stage in &mut self.stages {
            match stage {
                State::Filter { history, .. } => history.fill(0.0),
                State::Compressor { gain, .. } => *gain = 1.0,
                State::Echo { line, pos, .. } => {
                    line.fill(0.0);
                    *pos = 0;
                }
                _ => {}
            }
        }
    }
}

enum State {
    Gain(f64),
    Filter { high: bool, coeff: f64, history: [f64; 2] },
    Compressor { threshold: f64, exponent: f64, attack: f64, release: f64, gain: f64 },
    Echo { line: Vec<f64>, pos: usize, feedback: f64, mix: f64 },
    Clip(f64),
}

impl State {
    fn apply(&mut self, frame: &mut [f64]) {
        match self {
            Self::Gain(scale) => frame.iter_mut().for_each(|x| *x *= *scale),
            Self::Clip(limit) => frame.iter_mut().for_each(|x| *x = x.clamp(-*limit, *limit)),
            Self::Filter { high, coeff, history } => {
                // Trapezoidal one-pole. The complementary outputs sum to the input.
                for (x, z) in frame.iter_mut().zip(history) {
                    let delta = (*x - *z) * *coeff;
                    let low = *z + delta;
                    *z = low + delta;
                    *x = if *high { *x - low } else { low };
                }
            }
            Self::Compressor { threshold, exponent, attack, release, gain } => {
                let peak = frame.iter().fold(0.0_f64, |p, x| p.max(x.abs()));
                let target = if peak > *threshold { (peak / *threshold).powf(*exponent) } else { 1.0 };
                *gain += (target - *gain) * if target < *gain { *attack } else { *release };
                for x in frame {
                    *x *= *gain;
                }
            }
            Self::Echo { line, pos, feedback, mix } => {
                for x in frame {
                    let wet = line[*pos];
                    line[*pos] = *x + *feedback * wet;
                    *x = (1.0 - *mix) * *x + *mix * wet;
                    *pos += 1;
                    if *pos == line.len() {
                        *pos = 0;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chain(stages: Vec<Stage>) -> Chain {
        Chain { version: 1, stages }
    }

    fn compressor() -> Stage {
        Stage::Compressor { threshold_db: -12.0, ratio: 4.0, attack_ms: 1.0, release_ms: 40.0 }
    }

    #[test]
    fn split_stream_and_reset_match_offline() {
        let format = Format::new(48000, 2).unwrap();
        let chain = chain(vec![
            Stage::HighPass { hz: 80.0 },
            compressor(),
            Stage::Echo { delay_ms: 3.0, feedback: 0.5, mix: 0.4 },
            Stage::LowPass { hz: 10000.0 },
            Stage::Gain { db: 6.0 },
            Stage::Clip { ceiling_db: -1.0 },
        ]);
        let source: Vec<_> = (0..3400).map(|i| (i as f32 * 0.07).sin()).collect();
        let mut expected = source.clone();
        chain.render(&mut Pcm::new(format, &mut expected).unwrap(), || true).unwrap();
        let mut processor = chain.prepare(format).unwrap();
        for size in [2, 94, 512] {
            let mut split = source.clone();
            for block in split.chunks_mut(size) {
                processor.process_block(&mut Pcm::new(format, block).unwrap()).unwrap();
            }
            assert_eq!(split, expected);
            processor.reset();
        }
    }

    #[test]
    fn delayed_impulse_stays_left_and_decays() {
        let mut samples = [0.0; 50];
        samples[0] = 1.0;
        chain(vec![Stage::Echo { delay_ms: 1.0, feedback: 0.5, mix: 1.0 }])
            .render(&mut Pcm::new(Format::new(8000, 2).unwrap(), &mut samples).unwrap(), || true)
            .unwrap();
        assert_eq!(samples[16], 1.0);
        assert_eq!(samples[32], 0.5);
        assert_eq!(samples[48], 0.25);
        assert!(samples.iter().skip(1).step_by(2).all(|&v| v == 0.0));
    }

    #[test]
    fn linked_compression_preserves_balance_and_recovers() {
        let mut samples = [1.0, 0.25].repeat(1000);
        samples.extend([0.1, 0.025].repeat(2000));
        chain(vec![compressor()]).render(&mut Pcm::new(Format::new(8000, 2).unwrap(), &mut samples).unwrap(), || true).unwrap();
        assert!(samples[1998] < samples[0]);
        assert!(samples[2000] < samples[5998]);
        assert!(samples.as_chunks::<2>().0.iter().all(|s| s[0] == 4.0 * s[1]));
    }

    #[test]
    fn filters_separate_dc_and_alternating_samples() {
        let format = Format::new(48000, 2).unwrap();
        let mut low: Vec<f32> = (0..1024).flat_map(|i| [1.0, if i % 2 == 0 { 1.0 } else { -1.0 }]).collect();
        let mut high = low.clone();
        chain(vec![Stage::LowPass { hz: 1000.0 }]).render(&mut Pcm::new(format, &mut low).unwrap(), || true).unwrap();
        chain(vec![Stage::HighPass { hz: 1000.0 }]).render(&mut Pcm::new(format, &mut high).unwrap(), || true).unwrap();
        assert!(low[2046] > 0.99 && low[2047].abs() < 0.001);
        assert!(high[2046].abs() < 0.001 && high[2047] < -0.99);
    }

    #[test]
    fn rejects_bad_streams_and_over_budget_recipes() {
        let format = Format::new(192000, 2).unwrap();
        assert!(Pcm::new(format, &mut [1.0]).is_err());
        assert!(Pcm::new(format, &mut [f32::NAN, 0.0]).is_err());
        assert!(chain(vec![Stage::HighPass { hz: 96000.0 }]).prepare(format).is_err());
        assert!(chain(vec![Stage::Gain { db: f32::INFINITY }]).prepare(format).is_err());
        assert!(chain(vec![compressor(); MAX_STAGES + 1]).prepare(format).is_err());
        assert!(chain(vec![Stage::Echo { delay_ms: 2000.0, feedback: 0.0, mix: 0.5 }; 2]).prepare(format).is_err());
        let mut recipe = chain(vec![compressor()]);
        let mut processor = recipe.prepare(format).unwrap();
        recipe.version += 1;
        assert!(recipe.prepare(format).is_err());
        let mut values = vec![1.0; 2 * (MAX_BLOCK_FRAMES + 1)];
        assert!(processor.process_block(&mut Pcm::new(format, &mut values).unwrap()).is_err());
        assert!(processor.process_block(&mut Pcm::new(Format::new(44100, 1).unwrap(), &mut values[..2]).unwrap()).is_err());
        assert!(values.iter().all(|&x| x == 1.0));
    }

    #[test]
    fn cancellation_stops_between_frames_and_output_stays_finite() {
        let format = Format::new(44100, 2).unwrap();
        let mut values = [f32::MAX / 2.0; 2048];
        let mut calls = 0;
        let result = chain(vec![Stage::Gain { db: 24.0 }; MAX_STAGES]).render(&mut Pcm::new(format, &mut values).unwrap(), || {
            calls += 1;
            calls < 2
        });
        assert!(result.is_err());
        assert_eq!(values[0], f32::MAX);
        assert_eq!(values[2047], f32::MAX / 2.0);
        assert!(values.as_chunks::<2>().0.iter().all(|s| s[0] == s[1]));
    }
}
