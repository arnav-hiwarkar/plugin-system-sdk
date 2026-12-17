//! Bounded CPU filters on dense straight linear sRGB. Stage output privately.
use serde::{Deserialize, Serialize};

type Pixel = [f32; 4];
const MAX_PIXELS: usize = 4096 * 2160;
const MAX_RUN: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Right,
    Left,
    Down,
    Up,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Filter {
    ChromaKey { screen: [f32; 3], tolerance: f32, softness: f32, refine: f32, despill: f32 },
    PixelSort { direction: Direction, luminance: [f32; 2], max_run: u16 },
}

#[derive(Clone, Copy, Debug)]
pub struct Input<'a> {
    pub width: usize,
    pub height: usize,
    pub source: &'a [Pixel],
    /// Only 255 permits sampling for an effect or moving a pixel.
    pub mask: &'a [u8],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cost {
    pub pixels: usize,
    pub output_bytes: usize,
    pub scratch_bytes: usize,
}

fn check(cancelled: &mut impl FnMut() -> bool) -> Result<(), &'static str> {
    if cancelled() { Err("Filter cancelled.") } else { Ok(()) }
}

impl Filter {
    pub fn validate(&self) -> Result<(), &'static str> {
        let unit = |v| (0.0..=1.0).contains(&v);
        match *self {
            Self::ChromaKey { screen, tolerance, softness, refine, despill } => {
                let peak = screen.into_iter().fold(0.0, f32::max);
                let floor = screen.into_iter().fold(1.0, f32::min);
                if !screen.into_iter().all(unit) || peak - floor < 0.05 {
                    return Err("Choose a chromatic screen in linear RGB [0,1].");
                }
                if !unit(tolerance) || !(0.001..=1.0).contains(&softness) || tolerance + softness > 1.0 || !unit(refine) || !unit(despill) {
                    return Err("Invalid key thresholds or strengths.");
                }
            }
            Self::PixelSort { luminance: [low, high], max_run, .. } => {
                if !(-65536.0..=65536.0).contains(&low) || !(low..=65536.0).contains(&high) || !(2..=MAX_RUN).contains(&usize::from(max_run)) {
                    return Err("Invalid luminance interval or run limit.");
                }
            }
        }
        Ok(())
    }

    /// Frame storage excludes the borrowed source and mask. No heap scratch.
    pub fn cost(&self, width: usize, height: usize) -> Result<Cost, &'static str> {
        self.validate()?;
        let pixels = width.checked_mul(height).filter(|n| (1..=MAX_PIXELS).contains(n)).ok_or("Invalid filter dimensions.")?;
        Ok(Cost {
            pixels,
            output_bytes: pixels * size_of::<Pixel>(),
            scratch_bytes: match self {
                Self::ChromaKey { .. } => 0,
                Self::PixelSort { .. } => size_of::<[usize; MAX_RUN]>(),
            },
        })
    }

    /// Discard the entire destination on error. The source remains immutable.
    pub fn render(&self, input: Input<'_>, output: &mut [Pixel], mut cancelled: impl FnMut() -> bool) -> Result<(), &'static str> {
        let n = self.cost(input.width, input.height)?.pixels;
        if input.source.len() != n || input.mask.len() != n || output.len() != n {
            return Err("Expected aligned filter planes.");
        }
        for (i, &p) in input.source.iter().enumerate() {
            if i % 256 == 0 {
                check(&mut cancelled)?;
            }
            if input.mask[i] == 255 && (!(0.0..=1.0).contains(&p[3]) || !p[..3].iter().all(|v| (-65536.0..=65536.0).contains(v))) {
                return Err("Invalid linear RGBA sample.");
            }
            output[i] = p;
        }
        match *self {
            Self::ChromaKey { screen, tolerance, softness, refine, despill } => {
                let key = Key { screen: normalized(screen), tolerance, softness };
                for (i, dst) in output.iter_mut().enumerate() {
                    if i % 256 == 0 {
                        check(&mut cancelled)?;
                    }
                    if !input.visible(i) {
                        continue;
                    }
                    let matte = key.refined(input, i, refine);
                    dst[3] *= matte;
                    if despill > 0.0 && matte < 1.0 {
                        key.suppress(dst, despill * (1.0 - matte));
                    }
                }
            }
            Self::PixelSort { direction, luminance, max_run } => {
                input.sort(output, direction, luminance, usize::from(max_run), &mut cancelled)?;
            }
        }
        check(&mut cancelled)
    }
}

fn normalized(rgb: [f32; 3]) -> [f32; 3] {
    let peak = rgb.into_iter().fold(0.0001, f32::max);
    rgb.map(|c| c.max(0.0) / peak)
}

struct Key {
    screen: [f32; 3],
    tolerance: f32,
    softness: f32,
}

impl Key {
    fn matte(&self, [r, g, b, _]: Pixel) -> f32 {
        let distance = normalized([r, g, b]).into_iter().zip(self.screen).map(|(c, s)| (c - s).abs()).fold(0.0, f32::max);
        let t = ((distance - self.tolerance) / self.softness).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    // Leave hard decisions intact. Only visible axial neighbours vote on soft edges.
    fn refined(&self, input: Input<'_>, i: usize, refine: f32) -> f32 {
        let m = self.matte(input.source[i]);
        if refine == 0.0 || m == 0.0 || m == 1.0 {
            return m;
        }
        let w = input.width;
        let x = i % w;
        let mut sum = m;
        let mut weight = 1.0;
        for j in [(x > 0).then(|| i - 1), (x + 1 < w).then_some(i + 1), i.checked_sub(w), (i + w < input.source.len()).then_some(i + w)]
            .into_iter()
            .flatten()
        {
            if input.visible(j) {
                let p = input.source[j];
                sum += self.matte(p) * p[3];
                weight += p[3];
            }
        }
        (m + refine * (sum / weight - m)).clamp(0.0, 1.0)
    }

    // Remove positive screen chroma, preserving the RGB mean before range limiting.
    fn suppress(&self, p: &mut Pixel, amount: f32) {
        let mean = self.screen.iter().sum::<f32>() / 3.0;
        let axis = self.screen.map(|c| c - mean);
        let neutral = (p[0] + p[1] + p[2]) / 3.0;
        let projection: f32 = axis.iter().zip(&p[..3]).map(|(&a, &c)| a * (c - neutral)).sum();
        let scale = amount * projection.max(0.0) / axis.iter().map(|a| a * a).sum::<f32>();
        for (c, a) in p.iter_mut().zip(axis) {
            *c = (*c - scale * a).clamp(-65536.0, 65536.0);
        }
    }
}

fn luma([r, g, b, _]: Pixel) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

impl Input<'_> {
    fn visible(self, i: usize) -> bool {
        self.mask[i] == 255 && self.source[i][3] > 0.0
    }

    fn sort(
        self,
        output: &mut [Pixel],
        direction: Direction,
        [low, high]: [f32; 2],
        limit: usize,
        cancelled: &mut impl FnMut() -> bool,
    ) -> Result<(), &'static str> {
        let vertical = matches!(direction, Direction::Down | Direction::Up);
        let reverse = matches!(direction, Direction::Left | Direction::Up);
        let (lines, len, step) = if vertical { (self.width, self.height, self.width) } else { (self.height, self.width, 1) };
        let mut indices = [0usize; MAX_RUN];
        for line in 0..lines {
            let base = if vertical { line } else { line * self.width };
            let mut count = 0;
            for pos in 0..len {
                if pos % 256 == 0 {
                    check(cancelled)?;
                }
                let i = base + pos * step;
                let eligible = self.visible(i) && (low..=high).contains(&luma(self.source[i]));
                if eligible {
                    indices[count] = i;
                    count += 1;
                }
                if count > 0 && (!eligible || count == limit || pos + 1 == len) {
                    let first = indices[0];
                    let run = &mut indices[..count];
                    run.sort_unstable_by(|&a, &b| {
                        let order = luma(self.source[a]).total_cmp(&luma(self.source[b]));
                        (if reverse { order.reverse() } else { order }).then(a.cmp(&b))
                    });
                    for (offset, &src) in run.iter().enumerate() {
                        output[first + offset * step] = self.source[src];
                    }
                    count = 0;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(refine: f32, despill: f32) -> Filter {
        Filter::ChromaKey { screen: [0., 1., 0.], tolerance: 0.1, softness: 0.4, refine, despill }
    }

    fn sort(direction: Direction) -> Filter {
        Filter::PixelSort { direction, luminance: [0.1, 0.9], max_run: 3 }
    }

    fn grey(x: f32) -> Pixel {
        [x, x, x, 1.]
    }

    fn frame<'a>(width: usize, source: &'a [Pixel], mask: &'a [u8]) -> Input<'a> {
        Input { width, height: source.len() / width, source, mask }
    }

    fn render(filter: Filter, input: Input<'_>) -> Vec<Pixel> {
        let mut out = vec![[0.; 4]; input.source.len()];
        filter.render(input, &mut out, || false).unwrap();
        out
    }

    #[test]
    fn soft_edge_loses_spill_without_changing_coverage() {
        let pixels = [[0., 0.4, 0., 0.8], [0.3, 1., 0.3, 0.6], [2., 0., -0.1, 0.7]];
        let input = frame(3, &pixels, &[255; 3]);
        let raw = render(key(0., 0.), input);
        let clean = render(key(0., 1.), input);
        assert_eq!(clean[0][3], 0.);
        assert!(clean[1][3] > 0. && clean[1][3] < pixels[1][3]);
        assert_eq!(clean[1][3], raw[1][3]);
        assert!(clean[1][1] < raw[1][1]);
        assert_eq!(clean[2], pixels[2]);
    }

    #[test]
    fn refinement_respects_mask_alpha_and_row_boundaries() {
        let edge = [0.3, 1., 0.3, 1.];
        let screen = [0., 1., 0., 1.];
        let pixels = [screen, edge, grey(1.), [1., 0., 0., 0.]];
        let input = frame(2, &pixels, &[255; 4]);
        let raw = render(key(0., 0.), input);
        let refined = render(key(1., 0.), input);
        assert!(refined[1][3] < raw[1][3]);
        let masked = render(key(1., 0.), frame(2, &pixels, &[254, 255, 255, 255]));
        assert_eq!(masked[1], raw[1]);
        assert_eq!(masked[0], screen);
    }

    #[test]
    fn runs_stop_at_each_barrier_and_move_alpha_with_color() {
        let bright = [0.8, 0.8, 0.8, 0.4];
        let dark = grey(0.2);
        for (barrier, coverage) in [(grey(0.5), 0), (grey(0.5), 128), (grey(1.), 255), ([0.5, 0.5, 0.5, 0.], 255)] {
            let pixels = [bright, grey(0.6), barrier, grey(0.4), dark];
            let mask = [255, 255, coverage, 255, 255];
            let expected = [grey(0.6), bright, barrier, dark, grey(0.4)];
            for (width, direction) in [(5, Direction::Right), (1, Direction::Down)] {
                assert_eq!(render(sort(direction), frame(width, &pixels, &mask)), expected);
            }
        }
    }

    #[test]
    fn descending_columns_keep_ties_and_restart_at_limit() {
        let a = [0.4, 0.4, 0.4, 0.3];
        let b = grey(0.4);
        let pixels = [a, grey(0.2), b, grey(0.8), grey(0.7), grey(0.5), grey(0.85), grey(0.6)];
        let result = render(sort(Direction::Up), frame(2, &pixels, &[255; 8]));
        assert_eq!(result, [grey(0.7), grey(0.8), a, grey(0.5), b, grey(0.2), grey(0.85), grey(0.6)]);
    }

    #[test]
    fn reject_invalid_requests_and_cancel_during_processing() {
        assert!(key(f32::NAN, 0.).validate().is_err());
        assert!(sort(Direction::Left).cost(usize::MAX, 2).is_err());
        let pixels = [grey(0.5); 512];
        for filter in [key(1., 1.), sort(Direction::Left)] {
            let mut out = [[0.; 4]; 512];
            assert!(filter.render(frame(512, &pixels, &[]), &mut out, || false).is_err());
            let mut polls = 0;
            let result = filter.render(frame(512, &pixels, &[255; 512]), &mut out, || {
                polls += 1;
                polls >= 4
            });
            assert_eq!(result, Err("Filter cancelled."));
        }
    }
}
