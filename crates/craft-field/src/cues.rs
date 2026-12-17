//! Source-relative caption intervals and transient markers for native review.
use crate::audio::{Format, MAX_BLOCK_FRAMES};

pub const MAX_SRT_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_LINE_BYTES: usize = 256;
pub const MAX_CUES: usize = 8192;
pub const MAX_AUDIO_SECONDS: u64 = 3600;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CueError {
    Capacity,
    Encoding,
    Number,
    Timing,
    Overlap,
    Text,
    Controls,
    Pcm,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Caption {
    start_ms: u32,
    end_ms: u32,
    text: String,
}

impl Caption {
    pub fn start_ms(&self) -> u32 {
        self.start_ms
    }
    pub fn end_ms(&self) -> u32 {
        self.end_ms
    }
    pub fn text(&self) -> &str {
        &self.text
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Captions(Vec<Caption>);

fn timestamp(raw: &str) -> Result<u32, CueError> {
    let [a, b, b':', c, d, b':', e, f, b',', g, h, i] = *raw.as_bytes() else {
        return Err(CueError::Timing);
    };
    if ![a, b, c, d, e, f, g, h, i].iter().all(u8::is_ascii_digit) || c > b'5' || e > b'5' {
        return Err(CueError::Timing);
    }
    let digit = |x: u8| u32::from(x - b'0');
    let pair = |x, y| digit(x) * 10 + digit(y);
    Ok(pair(a, b) * 3_600_000 + pair(c, d) * 60_000 + pair(e, f) * 1000 + pair(g, h) * 10 + digit(i))
}

impl Captions {
    /// Strict numbered SRT in source order. Adjacent half-open intervals may touch.
    pub fn parse_srt(bytes: &[u8]) -> Result<Self, CueError> {
        if bytes.len() > MAX_SRT_BYTES {
            return Err(CueError::Capacity);
        }
        let input = std::str::from_utf8(bytes).map_err(|_| CueError::Encoding)?;
        let mut lines = input.strip_prefix('\u{feff}').unwrap_or(input).lines();
        let mut cues = Vec::new();
        let mut previous = 0;
        let mut last_end = 0;
        while let Some(index) = lines.find(|line| !line.trim().is_empty()) {
            if cues.len() >= MAX_CUES {
                return Err(CueError::Capacity);
            }
            if !index.bytes().all(|b| b.is_ascii_digit()) {
                return Err(CueError::Number);
            }
            let number = index.parse::<u32>().map_err(|_| CueError::Number)?;
            if number <= previous {
                return Err(CueError::Number);
            }
            let (start, end) = lines.next().and_then(|line| line.split_once(" --> ")).ok_or(CueError::Timing)?;
            let start_ms = timestamp(start)?;
            let end_ms = timestamp(end)?;
            if end_ms <= start_ms {
                return Err(CueError::Timing);
            }
            if start_ms < last_end {
                return Err(CueError::Overlap);
            }
            let mut text = String::new();
            for line in lines.by_ref().take_while(|line| !line.trim().is_empty()) {
                if line.len() > MAX_LINE_BYTES
                    || line.chars().any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
                    || line.contains("-->")
                    || text.contains('\n')
                {
                    return Err(CueError::Text);
                }
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(line);
            }
            if text.is_empty() {
                return Err(CueError::Text);
            }
            cues.push(Caption { start_ms, end_ms, text });
            last_end = end_ms;
            previous = number;
        }
        if cues.is_empty() {
            return Err(CueError::Text);
        }
        Ok(Self(cues))
    }

    pub fn entries(&self) -> &[Caption] {
        &self.0
    }

    pub fn at_ms(&self, ms: u32) -> Option<&Caption> {
        self.0.get(self.0.partition_point(|cue| cue.end_ms <= ms)).filter(|cue| cue.start_ms <= ms)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OnsetControls {
    /// Absolute linear PCM level in 0.001..=1.0.
    pub threshold: f32,
    /// Minimum interval between accepted attacks, in 20..=2000 ms.
    pub spacing_ms: u32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Markers {
    rate: u32,
    samples: Vec<u64>,
}

impl Markers {
    pub fn sample_rate(&self) -> u32 {
        self.rate
    }
    /// Zero-based sample offsets in the submitted mono stream.
    pub fn samples(&self) -> &[u64] {
        &self.samples
    }
}

/// A threshold crossing requires 10 ms below half threshold to rearm.
pub struct Onsets {
    controls: OnsetControls,
    spacing: u64,
    release: u32,
    quiet: u32,
    position: u64,
    markers: Markers,
    failed: Option<CueError>,
}

impl Onsets {
    pub fn new(sample_rate: u32, controls: OnsetControls) -> Result<Self, CueError> {
        let rate = Format::new(sample_rate, 1).map_err(|_| CueError::Controls)?.sample_rate();
        if !(0.001..=1.0).contains(&controls.threshold) || !(20..=2000).contains(&controls.spacing_ms) {
            return Err(CueError::Controls);
        }
        let release = rate.div_ceil(100);
        Ok(Self {
            controls,
            spacing: (u64::from(rate) * u64::from(controls.spacing_ms)).div_ceil(1000),
            release,
            quiet: release,
            position: 0,
            markers: Markers { rate, samples: Vec::new() },
            failed: None,
        })
    }

    /// Submit consecutive mono frames. Any error invalidates the entire analysis.
    pub fn push(&mut self, mono: &[f32], mut cancelled: impl FnMut() -> bool) -> Result<(), CueError> {
        if let Some(error) = self.failed {
            return Err(error);
        }
        let result = self.consume(mono, &mut cancelled);
        self.failed = result.err();
        result
    }

    fn consume(&mut self, mono: &[f32], cancelled: &mut impl FnMut() -> bool) -> Result<(), CueError> {
        if mono.is_empty() || mono.len() > MAX_BLOCK_FRAMES {
            return Err(CueError::Pcm);
        }
        if self.position + mono.len() as u64 > u64::from(self.markers.rate) * MAX_AUDIO_SECONDS {
            return Err(CueError::Capacity);
        }
        for block in mono.chunks(128) {
            if cancelled() {
                return Err(CueError::Cancelled);
            }
            for &sample in block {
                if !sample.is_finite() {
                    return Err(CueError::Pcm);
                }
                let level = sample.abs();
                if level >= self.controls.threshold {
                    if self.quiet == self.release && self.markers.samples.last().is_none_or(|&last| self.position - last >= self.spacing) {
                        if self.markers.samples.len() >= MAX_CUES {
                            return Err(CueError::Capacity);
                        }
                        self.markers.samples.push(self.position);
                    }
                    self.quiet = 0;
                } else if self.quiet < self.release {
                    self.quiet = if level < self.controls.threshold * 0.5 { self.quiet + 1 } else { 0 };
                }
                self.position += 1;
            }
        }
        Ok(())
    }

    pub fn finish(self, cancelled: impl FnOnce() -> bool) -> Result<Markers, CueError> {
        if let Some(error) = self.failed {
            return Err(error);
        }
        if cancelled() {
            return Err(CueError::Cancelled);
        }
        if self.position == 0 {
            return Err(CueError::Pcm);
        }
        Ok(self.markers)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HARBOR: &str = include_str!("../../../examples/cues/Harbor.srt");
    const STEPS: &str = include_str!("../../../examples/cues/Footsteps.tsv");
    const CONTROLS: OnsetControls = OnsetControls { threshold: 0.5, spacing_ms: 200 };

    #[test]
    fn unicode_and_half_open_boundaries_survive_windows_input() {
        let sheet = Captions::parse_srt(HARBOR.as_bytes()).unwrap();
        let windows = format!("\u{feff}{}", HARBOR.lines().collect::<Vec<_>>().join("\r\n"));
        assert_eq!(Captions::parse_srt(windows.as_bytes()).unwrap(), sheet);
        assert_eq!(sheet.at_ms(124), None);
        assert_eq!(sheet.at_ms(125).unwrap().text(), "First light 🌅");
        assert_eq!(sheet.at_ms(1499), sheet.entries().first());
        assert_eq!(sheet.at_ms(1500).unwrap().text(), "潮が満ちる\nThe tide comes in.");
        assert_eq!(sheet.at_ms(3250), None);
        assert_eq!(sheet.at_ms(5024).unwrap().end_ms(), 5025);
        assert_eq!(sheet.at_ms(5025), None);
    }

    #[test]
    fn malformed_and_unordered_input_never_returns_a_prefix() {
        assert_eq!(Captions::parse_srt(&[255]), Err(CueError::Encoding));
        for (from, to, why) in [
            ("2\n00:", "1\n00:", CueError::Number),
            ("00:00:01,500 -->", "00:00:01,499 -->", CueError::Overlap),
            ("00:00:04,000", "00:00:05,025", CueError::Timing),
            ("00:00:04,000", "00:60:04,000", CueError::Timing),
            ("00:00:04,000", "00:00:04,０", CueError::Timing),
            ("Café lights fade.", "", CueError::Text),
            ("Café lights fade.", "a\0b", CueError::Text),
            ("潮が満ちる", "one\ntwo", CueError::Text),
        ] {
            assert_eq!(Captions::parse_srt(HARBOR.replace("\r\n", "\n").replace(from, to).as_bytes()), Err(why));
        }
    }

    #[test]
    fn limits_count_bytes_and_entries_independently() {
        let line = "é".repeat(MAX_LINE_BYTES / 2);
        let input = HARBOR.replace("Café lights fade.", &line);
        assert!(Captions::parse_srt(input.as_bytes()).is_ok());
        assert_eq!(Captions::parse_srt(input.replace(&line, &(line.clone() + "x")).as_bytes()), Err(CueError::Text));
        assert_eq!(Captions::parse_srt(&vec![b' '; MAX_SRT_BYTES + 1]), Err(CueError::Capacity));
        let mut input = String::new();
        for n in 0..MAX_CUES {
            let clock = |s: usize| format!("{:02}:{:02}:{:02},000", s / 3600, s / 60 % 60, s % 60);
            input.push_str(&format!("{}\n{} --> {}\nx\n\n", n + 1, clock(n), clock(n + 1)));
        }
        assert!(Captions::parse_srt(input.as_bytes()).is_ok());
        input.push_str(HARBOR);
        assert_eq!(Captions::parse_srt(input.as_bytes()), Err(CueError::Capacity));
    }

    fn scan(pcm: &[f32], block: usize, controls: OnsetControls) -> Markers {
        let mut scan = Onsets::new(8000, controls).unwrap();
        for part in pcm.chunks(block) {
            scan.push(part, || false).unwrap();
        }
        scan.finish(|| false).unwrap()
    }

    #[test]
    fn spacing_and_threshold_are_inclusive_across_arbitrary_chunks() {
        let mut pcm = vec![0.0; 4801];
        for row in STEPS.lines().skip(1) {
            let (at, value) = row.split_once('\t').unwrap();
            pcm[at.parse::<usize>().unwrap()] = value.parse().unwrap();
        }
        let expected = scan(&pcm, MAX_BLOCK_FRAMES, CONTROLS);
        assert_eq!(expected.samples(), &[0, 1600, 4800]);
        assert_eq!(scan(&pcm, 37, CONTROLS), expected);
        assert_eq!(scan(&pcm, 1, OnsetControls { threshold: 0.1, spacing_ms: 80 }).samples(), &[0, 640, 1600, 3200, 4800]);
    }

    #[test]
    fn sustained_audio_needs_a_quiet_gap_before_retriggering() {
        let mut pcm = vec![0.8; 4000];
        pcm[1700..1779].fill(0.0);
        pcm[3400..3480].fill(0.0);
        assert_eq!(scan(&pcm, 17, CONTROLS).samples(), &[0, 3480]);
        assert!(scan(&[0.0; 256], 128, CONTROLS).samples().is_empty());
    }

    #[test]
    fn errors_and_cancellation_discard_every_marker() {
        assert!(Onsets::new(0, CONTROLS).is_err());
        assert!(Onsets::new(8000, OnsetControls { threshold: f32::NAN, ..CONTROLS }).is_err());
        assert!(Onsets::new(8000, OnsetControls { spacing_ms: 0, ..CONTROLS }).is_err());
        let mut scan = Onsets::new(8000, CONTROLS).unwrap();
        let mut calls = 0;
        assert_eq!(
            scan.push(&[1.0; 256], || {
                calls += 1;
                calls > 1
            }),
            Err(CueError::Cancelled)
        );
        assert_eq!(scan.finish(|| false), Err(CueError::Cancelled));
        let mut scan = Onsets::new(8000, CONTROLS).unwrap();
        assert_eq!(scan.push(&[1.0, f32::INFINITY], || false), Err(CueError::Pcm));
        assert_eq!(scan.push(&[0.0], || false), Err(CueError::Pcm));
        assert_eq!(scan.finish(|| false), Err(CueError::Pcm));
        let mut scan = Onsets::new(8000, CONTROLS).unwrap();
        scan.push(&[1.0], || false).unwrap();
        assert_eq!(scan.finish(|| true), Err(CueError::Cancelled));
    }

    #[test]
    fn marker_overflow_fails_the_whole_stream() {
        let mut scan = Onsets::new(8000, OnsetControls { spacing_ms: 20, ..CONTROLS }).unwrap();
        let mut pulse = [0.0; 160];
        pulse[0] = 1.0;
        for _ in 0..MAX_CUES {
            scan.push(&pulse, || false).unwrap();
        }
        assert_eq!(scan.push(&pulse, || false), Err(CueError::Capacity));
        assert_eq!(scan.finish(|| false), Err(CueError::Capacity));
    }
}
