//! Reviewable, half-open sequence cuts from contiguous planar PCM.
use serde::{Deserialize, Serialize};

pub const TICKS_PER_SECOND: i64 = 254_016_000_000;
pub const MAX_CUTS: usize = 4096;
pub const MAX_BLOCK_FRAMES: usize = 8192;
const TPS: i128 = TICKS_PER_SECOND as i128;
const MS: i128 = TPS / 1000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Quiet {
    /// Absolute peak amplitude, full scale = 1.
    pub enter: f32,
    pub leave: f32,
    pub window_ms: u32,
    pub min_pause_ms: u32,
    /// Quiet time retained after preceding speech and before following speech.
    pub after_ms: u32,
    pub before_ms: u32,
}

impl Default for Quiet {
    fn default() -> Self {
        Self { enter: 0.01, leave: 0.02, window_ms: 10, min_pause_ms: 500, after_ms: 120, before_ms: 80 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: i64,
    pub end: i64,
}

#[derive(Clone, Copy, Debug)]
pub struct Input {
    pub span: Span,
    pub fps_num: i64,
    pub fps_den: i64,
    pub sample_rate: u32,
    pub channels: usize,
}

impl Quiet {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !(0.0 <= self.enter && self.enter < self.leave && self.leave <= 1.0) {
            return Err("Expected 0 <= enter < leave <= 1.");
        }
        if !(1..=100).contains(&self.window_ms)
            || !(self.window_ms..=60_000).contains(&self.min_pause_ms)
            || self.after_ms > 10_000
            || self.before_ms > 10_000
        {
            return Err("Invalid quiet window, pause or speech handles.");
        }
        Ok(())
    }

    pub fn start(&self, input: Input) -> Result<Planner, &'static str> {
        self.validate()?;
        let Span { start, end } = input.span;
        if start < 0
            || end <= start
            || i128::from(end - start) > 86_400 * TPS
            || !(8000..=192000).contains(&input.sample_rate)
            || !(1..=32).contains(&input.channels)
            || !(1..=1_000_000).contains(&input.fps_den)
            || !(input.fps_den..=1000 * input.fps_den).contains(&input.fps_num)
        {
            return Err("Invalid quiet input range, rate or channel count.");
        }
        let rate = i128::from(input.sample_rate);
        let expected = ceil(i128::from(end - start) * rate, TPS) as u64;
        let window = ceil(i128::from(self.window_ms) * rate, 1000) as u64;
        Ok(Planner { settings: self.clone(), input, expected, window, seen: 0, peak: 0.0, pause: None, cuts: Vec::new(), failed: false })
    }
}

// Nonnegative operands. Input bounds keep frame products below 2^96.
fn ceil(n: i128, d: i128) -> i128 {
    (n + d - 1) / d
}

pub struct Planner {
    settings: Quiet,
    input: Input,
    expected: u64,
    window: u64,
    seen: u64,
    peak: f32,
    pause: Option<u64>,
    cuts: Vec<Span>,
    failed: bool,
}

impl Planner {
    /// Total sample frames per channel required across all blocks.
    pub fn expected_frames(&self) -> u64 {
        self.expected
    }

    /// A failed push invalidates the entire plan, even if the caller ignores the error.
    pub fn push(&mut self, planes: &[&[f32]], mut cancelled: impl FnMut() -> bool) -> Result<(), &'static str> {
        if self.failed {
            return Err("Discard the failed quiet planner.");
        }
        self.failed = true;
        let n = planes.first().map_or(0, |p| p.len());
        if planes.len() != self.input.channels
            || !(1..=MAX_BLOCK_FRAMES).contains(&n)
            || self.seen + n as u64 > self.expected
            || planes.iter().any(|p| p.len() != n)
        {
            return Err("Invalid quiet PCM block.");
        }
        for i in 0..n {
            if i % 256 == 0 && cancelled() {
                return Err("Quiet analysis cancelled.");
            }
            for plane in planes {
                let sample = plane[i];
                if !sample.is_finite() {
                    return Err("Non-finite quiet PCM.");
                }
                self.peak = self.peak.max(sample.abs());
            }
            self.seen += 1;
            if self.seen.is_multiple_of(self.window) || self.seen == self.expected {
                let first = (self.seen - 1) / self.window * self.window;
                if self.pause.is_some() {
                    if self.peak >= self.settings.leave {
                        self.close(first)?;
                    }
                } else if self.peak <= self.settings.enter {
                    self.pause = Some(first);
                }
                self.peak = 0.0;
            }
        }
        self.failed = false;
        Ok(())
    }

    /// Only a completely analysed stream can produce a proposal.
    pub fn finish(mut self, mut cancelled: impl FnMut() -> bool) -> Result<Vec<Span>, &'static str> {
        if cancelled() {
            return Err("Quiet analysis cancelled.");
        }
        if self.failed || self.seen != self.expected {
            return Err("Incomplete quiet analysis.");
        }
        self.close(self.seen)?;
        Ok(self.cuts)
    }

    fn close(&mut self, last: u64) -> Result<(), &'static str> {
        let Some(first) = self.pause.take() else {
            return Ok(());
        };
        let rate = i128::from(self.input.sample_rate);
        // Keep the fractional sample remainder through the minimum-duration test.
        let left = i128::from(first) * TPS;
        let right = (i128::from(last) * TPS).min(i128::from(self.input.span.end - self.input.span.start) * rate);
        if right - left < i128::from(self.settings.min_pause_ms) * MS * rate {
            return Ok(());
        }
        let origin = i128::from(self.input.span.start);
        let low = origin + ceil(left, rate) + i128::from(self.settings.after_ms) * MS;
        let high = origin + right / rate - i128::from(self.settings.before_ms) * MS;
        if low >= high {
            return Ok(());
        }
        // FilmCraft tick_of(f) = ceil(f * period). Invert that ceiling for
        // the first boundary >= low, including low itself at nonintegral rates.
        let period = TPS * i128::from(self.input.fps_den);
        let num = i128::from(self.input.fps_num);
        let first_frame = if low == 0 { 0 } else { (low - 1) * num / period + 1 };
        let last_frame = high * num / period;
        if first_frame >= last_frame {
            return Ok(());
        }
        if self.cuts.len() >= MAX_CUTS {
            return Err("Too many quiet cuts.");
        }
        // Both boundaries now lie inside the original i64 span.
        self.cuts.push(Span { start: ceil(first_frame * period, num) as i64, end: ceil(last_frame * period, num) as i64 });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SECOND: i64 = TICKS_PER_SECOND;
    fn input() -> Input {
        Input { span: Span { start: 0, end: SECOND }, fps_num: 25, fps_den: 1, sample_rate: 8000, channels: 1 }
    }
    fn bare() -> Quiet {
        Quiet { after_ms: 0, before_ms: 0, ..Quiet::default() }
    }

    #[test]
    fn peak_hysteresis_and_handles_are_block_independent() {
        let settings = Quiet::default();
        let mut right = [-0.015; 8000];
        right[..800].fill(-settings.leave);
        right[800..1600].fill(settings.enter);
        right[6400] = settings.leave;
        let left = [0.0; 8000];
        for size in [1, 79, 80, 113, 8000] {
            let mut p = settings.start(Input { channels: 2, ..input() }).unwrap();
            for (a, b) in left.chunks(size).zip(right.chunks(size)) {
                p.push(&[a, b], || false).unwrap();
            }
            assert_eq!(p.finish(|| false).unwrap(), [Span { start: 6 * SECOND / 25, end: 18 * SECOND / 25 }]);
        }
    }

    #[test]
    fn minimum_uses_real_tail_and_partial_window_speech_is_protected() {
        for (extra, last, expected) in [(-1, 0.0, None), (0, 0.0, Some(SECOND / 2)), (1, 1.0, Some(SECOND / 2))] {
            let mut p = bare().start(Input { span: Span { start: 0, end: SECOND / 2 + extra }, fps_num: 30, ..input() }).unwrap();
            let mut samples = vec![0.0; p.expected_frames() as usize];
            *samples.last_mut().unwrap() = last;
            p.push(&[&samples], || false).unwrap();
            assert_eq!(p.finish(|| false).unwrap(), expected.map(|end| Span { start: 0, end }).into_iter().collect::<Vec<_>>());
        }
    }

    #[test]
    fn absolute_ntsc_grid_near_tick_limit() {
        let step = SECOND * 1001 / 30000;
        let end = i64::MAX / step * step;
        let start = end - 30 * step + 1;
        let mut p = bare().start(Input { span: Span { start, end }, fps_num: 30000, fps_den: 1001, ..input() }).unwrap();
        assert_eq!(p.expected_frames(), 8008);
        p.push(&[&[0.0; 8008]], || false).unwrap();
        assert_eq!(p.finish(|| false).unwrap(), [Span { start: end - 29 * step, end }]);
    }

    #[test]
    fn nonintegral_frame_boundary_is_retained() {
        let start = (SECOND + 40) / 41;
        let span = Span { start, end: start + SECOND };
        let mut p = bare().start(Input { span, fps_num: 41, ..input() }).unwrap();
        p.push(&[&[0.0; 8000]], || false).unwrap();
        assert_eq!(p.finish(|| false).unwrap(), [span]);
    }

    #[test]
    fn invalid_or_aborted_stream_never_returns_partial_cuts() {
        assert!(Quiet { enter: f32::NAN, ..bare() }.validate().is_err());
        assert!(bare().start(Input { fps_den: i64::MAX, ..input() }).is_err());
        let mut p = bare().start(input()).unwrap();
        let mut polls = 0;
        assert!(
            p.push(&[&[0.0; 8000]], || {
                polls += 1;
                polls == 2
            })
            .is_err()
        );
        assert!(p.push(&[&[0.0]], || false).is_err());
        assert!(p.finish(|| false).is_err());
        let mut p = bare().start(input()).unwrap();
        assert!(p.push(&[&[f32::INFINITY]], || false).is_err());
        let mut p = bare().start(input()).unwrap();
        p.push(&[&[0.0; 8000]], || false).unwrap();
        assert!(p.push(&[&[0.0]], || false).is_err());
        assert!(p.finish(|| false).is_err());
        let mut p = bare().start(input()).unwrap();
        p.push(&[&[0.0; 8000]], || false).unwrap();
        assert!(p.finish(|| true).is_err());
        assert!(bare().start(input()).unwrap().finish(|| false).is_err());
    }

    #[test]
    fn cut_limit_fails_instead_of_truncating() {
        let settings = Quiet { window_ms: 1, min_pause_ms: 1, ..bare() };
        let n = (MAX_CUTS + 1) as i64;
        let mut p = settings.start(Input { span: Span { start: 0, end: (2 * n - 1) * (SECOND / 1000) }, fps_num: 1000, ..input() }).unwrap();
        for _ in 0..MAX_CUTS {
            p.push(&[&[0.0; 8]], || false).unwrap();
            p.push(&[&[1.0; 8]], || false).unwrap();
        }
        p.push(&[&[0.0; 8]], || false).unwrap();
        assert_eq!(p.finish(|| false), Err("Too many quiet cuts."));
    }
}
