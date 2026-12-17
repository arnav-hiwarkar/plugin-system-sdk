//! Manual two-scale retouching on a host-approved straight RGBA8 rectangle.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Retouch {
    pub detail_radius: u16,
    pub tone_radius: u16,
    pub tone_smoothing: f32,
    pub texture_gain: f32,
}

impl Default for Retouch {
    fn default() -> Self {
        Self {
            detail_radius: 3,
            tone_radius: 12,
            tone_smoothing: 0.45,
            texture_gain: 0.9,
        }
    }
}

/// Dense, aligned, row-major planes. Only selection grants sampling.
/// The painted mask controls application independently of the filter support.
#[derive(Clone, Copy, Debug)]
pub struct Input<'a> {
    pub width: usize,
    pub height: usize,
    pub source: &'a [[u8; 4]],
    pub selection: &'a [u8],
    pub mask: &'a [u8],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cost {
    pub pixels: usize,
    pub scratch_bytes: usize,
    pub output_bytes: usize,
    pub max_source_reads: usize,
}

/// Weighted RGB and total weight. Even 513² * 255³ fits in u64.
#[derive(Clone, Copy, Default)]
struct Sum([u64; 4]);

impl Sum {
    fn update(&mut self, other: Self, add: bool) {
        for (v, n) in self.0.iter_mut().zip(other.0) {
            if add {
                *v += n;
            } else {
                *v -= n;
            }
        }
    }

    fn mean(self, c: usize) -> f64 {
        self.0[c] as f64 / self.0[3] as f64
    }
}

impl Input<'_> {
    fn sample(self, i: usize) -> Sum {
        let selected = self.selection[i];
        if selected == 0 {
            return Sum::default();
        }
        let p = self.source[i];
        let w = u64::from(selected) * u64::from(p[3]);
        Sum([
            u64::from(p[0]) * w,
            u64::from(p[1]) * w,
            u64::from(p[2]) * w,
            w,
        ])
    }
}

fn check(cancelled: &mut impl FnMut() -> bool) -> Result<(), &'static str> {
    if cancelled() {
        Err("Retouch cancelled.")
    } else {
        Ok(())
    }
}

struct Window {
    radius: usize,
    columns: Vec<Sum>,
    row_sum: Sum,
}

impl Window {
    fn new(width: usize, radius: u16) -> Result<Self, &'static str> {
        let mut columns = Vec::new();
        columns
            .try_reserve_exact(width)
            .map_err(|_| "Cannot allocate retouch columns.")?;
        columns.resize(width, Sum::default());
        Ok(Self {
            radius: usize::from(radius),
            columns,
            row_sum: Sum::default(),
        })
    }

    fn begin_row(
        &mut self,
        input: Input<'_>,
        y: usize,
        cancelled: &mut impl FnMut() -> bool,
    ) -> Result<(), &'static str> {
        let r = self.radius;
        let first = if y == 0 { 0 } else { y + r };
        let last = (y + r + 1).min(input.height);
        // Each input row enters once and leaves at most once per scale.
        if y > r {
            self.update_columns(input, y - r - 1, false, cancelled)?;
        }
        for row in first..last {
            self.update_columns(input, row, true, cancelled)?;
        }
        self.row_sum = Sum::default();
        for &column in self.columns.iter().take(r) {
            self.row_sum.update(column, true);
        }
        Ok(())
    }

    fn update_columns(
        &mut self,
        input: Input<'_>,
        row: usize,
        add: bool,
        cancelled: &mut impl FnMut() -> bool,
    ) -> Result<(), &'static str> {
        for (x, column) in self.columns.iter_mut().enumerate() {
            if x % 256 == 0 {
                check(cancelled)?;
            }
            column.update(input.sample(row * input.width + x), add);
        }
        Ok(())
    }

    fn advance(&mut self, x: usize) -> Sum {
        if x > self.radius {
            self.row_sum
                .update(self.columns[x - self.radius - 1], false);
        }
        if let Some(&column) = self.columns.get(x + self.radius) {
            self.row_sum.update(column, true);
        }
        self.row_sum
    }
}

impl Retouch {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.detail_radius == 0
            || self.detail_radius >= self.tone_radius
            || self.tone_radius > 256
        {
            return Err("Expected 1 <= detail radius < tone radius <= 256.");
        }
        if !(0.0..=1.0).contains(&self.tone_smoothing) || !(0.0..=2.0).contains(&self.texture_gain)
        {
            return Err("Invalid retouch smoothing or texture gain.");
        }
        Ok(())
    }

    /// Admission before acquiring input. Scratch counts heap payload only.
    pub fn cost(&self, width: usize, height: usize) -> Result<Cost, &'static str> {
        self.validate()?;
        if !(1..=65536).contains(&width) || !(1..=65536).contains(&height) {
            return Err("Invalid retouch dimensions.");
        }
        let pixels = width
            .checked_mul(height)
            .filter(|&n| n <= 64 * 1024 * 1024)
            .ok_or("Retouch rectangle too large.")?;
        Ok(Cost {
            pixels,
            scratch_bytes: width * (2 * size_of::<Sum>() + 5),
            output_bytes: pixels * 5,
            max_source_reads: pixels * 5,
        })
    }

    /// Stage unblended layer pixels and separate editable coverage, top to bottom.
    /// Discard all staged rows on error. A successful return does not commit.
    pub fn render(
        &self,
        input: Input<'_>,
        mut cancelled: impl FnMut() -> bool,
        mut stage: impl FnMut(usize, &[[u8; 4]], &[u8]) -> Result<(), &'static str>,
    ) -> Result<(), &'static str> {
        let n = self.cost(input.width, input.height)?.pixels;
        if input.source.len() != n || input.selection.len() != n || input.mask.len() != n {
            return Err("Misaligned retouch planes.");
        }
        check(&mut cancelled)?;
        let mut fine = Window::new(input.width, self.detail_radius)?;
        let mut broad = Window::new(input.width, self.tone_radius)?;
        let mut pixels = Vec::new();
        let mut coverage = Vec::new();
        pixels
            .try_reserve_exact(input.width)
            .map_err(|_| "Cannot allocate retouch row.")?;
        coverage
            .try_reserve_exact(input.width)
            .map_err(|_| "Cannot allocate retouch coverage.")?;
        for y in 0..input.height {
            fine.begin_row(input, y, &mut cancelled)?;
            broad.begin_row(input, y, &mut cancelled)?;
            pixels.clear();
            coverage.clear();
            for x in 0..input.width {
                if x % 256 == 0 {
                    check(&mut cancelled)?;
                }
                let low = fine.advance(x);
                let wide = broad.advance(x);
                let i = y * input.width + x;
                let selected = input.selection[i];
                let mut p = if selected == 0 {
                    [0; 4]
                } else {
                    input.source[i]
                };
                if p[3] == 0 {
                    pixels.push([0; 4]);
                    coverage.push(0);
                    continue;
                }
                // Both windows contain the selected, visible center.
                for (c, v) in p[..3].iter_mut().enumerate() {
                    let base = low.mean(c);
                    let original = f64::from(*v);
                    let tone = f64::from(self.tone_smoothing) * (wide.mean(c) - base);
                    let detail = (f64::from(self.texture_gain) - 1.0) * (original - base);
                    *v = (original + tone + detail).round().clamp(0.0, 255.0) as u8;
                }
                pixels.push(p);
                coverage.push(((u16::from(selected) * u16::from(input.mask[i]) + 127) / 255) as u8);
            }
            check(&mut cancelled)?;
            stage(y, &pixels, &coverage)?;
        }
        check(&mut cancelled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collect(settings: &Retouch, input: Input<'_>) -> (Vec<[u8; 4]>, Vec<u8>) {
        let mut out = (Vec::new(), Vec::new());
        settings
            .render(
                input,
                || false,
                |y, row, coverage| {
                    assert_eq!(out.0.len(), y * input.width);
                    out.0.extend_from_slice(row);
                    out.1.extend_from_slice(coverage);
                    Ok(())
                },
            )
            .unwrap();
        out
    }

    #[test]
    fn rolling_matches_clipped_weighted_boxes() {
        for (width, height) in [(1, 1), (1, 17), (15, 1), (13, 11)] {
            let n = width * height;
            let source: Vec<_> = (0..n)
                .map(|i| [(i * 37) as u8, (i * 13) as u8, 81, (i * 59) as u8])
                .collect();
            let selection: Vec<_> = (0..n).map(|i| [0, 1, 128, 255][i % 4]).collect();
            let mask = vec![128; n];
            let input = Input {
                width,
                height,
                source: &source,
                selection: &selection,
                mask: &mask,
            };
            let settings = Retouch {
                detail_radius: 1,
                tone_radius: 4,
                tone_smoothing: 0.5,
                texture_gain: 1.5,
            };
            let (pixels, coverage) = collect(&settings, input);
            for i in 0..n {
                if selection[i] == 0 || source[i][3] == 0 {
                    assert_eq!((pixels[i], coverage[i]), ([0; 4], 0));
                    continue;
                }
                assert_eq!(pixels[i][3], source[i][3]);
                assert_eq!(
                    coverage[i],
                    (f64::from(selection[i]) * 128.0 / 255.0).round() as u8
                );
                for c in 0..3 {
                    let mean = |r: usize| {
                        let mut total = 0.0;
                        let mut weight = 0.0;
                        for j in 0..n {
                            if (i % width).abs_diff(j % width) <= r
                                && (i / width).abs_diff(j / width) <= r
                            {
                                let w = f64::from(selection[j]) * f64::from(source[j][3]);
                                weight += w;
                                total += w * f64::from(source[j][c]);
                            }
                        }
                        total / weight
                    };
                    let expected =
                        (mean(1) + mean(4)) * 0.5 + 1.5 * (f64::from(source[i][c]) - mean(1));
                    assert!(
                        (f64::from(pixels[i][c]) - expected.clamp(0.0, 255.0)).abs() <= 0.5000001
                    );
                }
            }
        }
    }

    #[test]
    fn paint_changes_coverage_only_and_hidden_colors_never_bleed() {
        let mut source = [[0, 0, 0, 255], [90, 90, 90, 127], [255; 4], [255, 0, 0, 0]];
        let settings = Retouch {
            detail_radius: 1,
            tone_radius: 2,
            tone_smoothing: 0.0,
            texture_gain: 0.0,
        };
        let run = |source: &[[u8; 4]], mask: &[u8]| {
            collect(
                &settings,
                Input {
                    width: 4,
                    height: 1,
                    source,
                    selection: &[255, 255, 0, 255],
                    mask,
                },
            )
        };
        let (a, m) = run(&source, &[0, 128, 255, 255]);
        assert_eq!(m, [0, 128, 0, 0]);
        assert!(a[1][0] > 0 && a[1][0] < 90);
        source[2] = [0; 4];
        source[3] = [0, 255, 255, 0];
        let (b, m2) = run(&source, &[255; 4]);
        assert_eq!(a, b);
        assert_eq!(m2, [255, 255, 0, 0]);
    }

    #[test]
    fn neutral_is_exact_and_failure_stops_staging() {
        let settings = Retouch {
            tone_smoothing: 0.0,
            texture_gain: 1.0,
            ..Retouch::default()
        };
        let input = Input {
            width: 1,
            height: 2,
            source: &[[255, 0, 5, 128], [0, 250, 77, 1]],
            selection: &[255; 2],
            mask: &[255; 2],
        };
        assert_eq!(collect(&settings, input).0.as_slice(), input.source);
        let rows = std::cell::Cell::new(0);
        assert!(
            settings
                .render(
                    input,
                    || rows.get() > 0,
                    |_, _, _| {
                        rows.set(rows.get() + 1);
                        Ok(())
                    }
                )
                .is_err()
        );
        assert_eq!(rows.get(), 1);
        assert_eq!(
            settings.render(input, || false, |_, _, _| Err("full")),
            Err("full")
        );
        assert!(
            settings
                .render(Input { mask: &[], ..input }, || false, |_, _, _| panic!())
                .is_err()
        );
        assert!(settings.cost(65536, 65536).is_err());
        assert!(
            Retouch {
                texture_gain: f32::NAN,
                ..settings
            }
            .validate()
            .is_err()
        );
    }
}
