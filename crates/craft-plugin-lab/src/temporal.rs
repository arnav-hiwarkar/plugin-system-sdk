pub type LinearRgb = [f32; 3];

#[derive(Clone, Copy)]
pub struct Frame<'a> {
    pub index: u64,
    pub pixels: &'a [LinearRgb],
}

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    Layout,
    InvalidColor,
    NonAdjacent,
}

#[derive(Debug, PartialEq)]
pub struct Denoised {
    pub pixels: Vec<LinearRgb>,
    pub rejected_cuts: usize,
    pub accepted_samples: usize,
}

const MAX_PIXELS: usize = 512 * 512;
const CUT_DELTA: f32 = 0.20;
const MOTION_DELTA: f32 = 0.06;

pub fn denoise(previous: Option<Frame<'_>>, current: Frame<'_>, next: Option<Frame<'_>>) -> Result<Denoised, Refusal> {
    let len = current.pixels.len();
    if !(1..=MAX_PIXELS).contains(&len) {
        return Err(Refusal::Layout);
    }
    if previous.is_some_and(|frame| frame.index.checked_add(1) != Some(current.index))
        || next.is_some_and(|frame| current.index.checked_add(1) != Some(frame.index))
    {
        return Err(Refusal::NonAdjacent);
    }

    let mut neighbors = [previous, next];
    for frame in std::iter::once(current).chain(neighbors.into_iter().flatten()) {
        if frame.pixels.len() != len {
            return Err(Refusal::Layout);
        }
        if !frame.pixels.iter().flatten().all(|v| (0.0..=1.0).contains(v)) {
            return Err(Refusal::InvalidColor);
        }
    }

    let mut rejected_cuts = 0;
    for neighbor in &mut neighbors {
        if let Some(frame) = neighbor {
            let changed = current.pixels.iter().zip(frame.pixels).filter(|(center, adjacent)| difference(**center, **adjacent) > CUT_DELTA).count();
            if changed > len / 2 {
                *neighbor = None;
                rejected_cuts += 1;
            }
        }
    }

    let mut accepted_samples = 0;
    let mut pixels = Vec::with_capacity(len);
    for (offset, &center) in current.pixels.iter().enumerate() {
        let mut output = center;
        for frame in neighbors.into_iter().flatten() {
            let adjacent = frame.pixels[offset];
            if difference(center, adjacent) <= MOTION_DELTA {
                for (value, (sample, reference)) in output.iter_mut().zip(adjacent.into_iter().zip(center)) {
                    *value += 0.25 * (sample - reference);
                }
                accepted_samples += 1;
            }
        }
        pixels.push(output);
    }

    Ok(Denoised { pixels, rejected_cuts, accepted_samples })
}

fn difference(a: LinearRgb, b: LinearRgb) -> f32 {
    a.into_iter().zip(b).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
}

pub fn demo() -> String {
    let previous = [[0.50; 3], [0.44; 3], [0.18; 3], [0.50; 3]];
    let current = [[0.54; 3], [0.40; 3], [0.78; 3], [0.46; 3]];
    let next = [[0.95; 3], [0.95; 3], [0.77; 3], [0.95; 3]];
    match denoise(Some(Frame { index: 7, pixels: &previous }), Frame { index: 8, pixels: &current }, Some(Frame { index: 9, pixels: &next })) {
        Ok(result) => format!(
            "Temporal denoise on 4 linear RGB pixels: static error {:.3} → {:.3}, moving sample {:.3} → {:.3}, {} adjacent samples used, {} cut rejected",
            (current[0][0] - 0.5).abs(),
            (result.pixels[0][0] - 0.5).abs(),
            current[2][0],
            result.pixels[2][0],
            result.accepted_samples,
            result.rejected_cuts,
        ),
        Err(error) => format!("Temporal denoise refused: {error:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smooths_flat_noise_and_preserves_moving_color() {
        let previous = [[0.49; 3], [0.5, 0.2, 0.5], [0.5; 3]];
        let center = [[0.54; 3], [0.5, 0.8, 0.5], [0.5; 3]];
        let next = [[0.50; 3], [0.5, 0.2, 0.5], [0.5; 3]];
        let result =
            denoise(Some(Frame { index: 3, pixels: &previous }), Frame { index: 4, pixels: &center }, Some(Frame { index: 5, pixels: &next }))
                .unwrap();
        assert!((result.pixels[0][0] - 0.5).abs() < (center[0][0] - 0.5).abs());
        assert_eq!(result.pixels[1], center[1]);
        assert_eq!(result.rejected_cuts, 0);
    }

    #[test]
    fn cut_excludes_even_the_pixels_that_match_and_seek_has_no_history() {
        let center_pixels = [[0.5; 3]; 3];
        let cut_pixels = [[0.2; 3], [0.8; 3], [0.54; 3]];
        let center = Frame { index: 11, pixels: &center_pixels };
        let cut = Frame { index: 10, pixels: &cut_pixels };
        let first = denoise(Some(cut), center, None).unwrap();
        denoise(None, cut, Some(center)).unwrap();
        assert_eq!(denoise(Some(cut), center, None).unwrap(), first);
        assert_eq!(first.pixels, center_pixels);
        assert_eq!(first.rejected_cuts, 1);
        assert_eq!(first.accepted_samples, 0);
    }

    #[test]
    fn rejects_invalid_frame_sets_and_handles_clip_boundaries() {
        let center = Frame { index: 0, pixels: &[[0.3; 3]] };
        assert_eq!(denoise(None, center, None).unwrap().pixels, center.pixels);
        let distant = Frame { index: u64::MAX, ..center };
        assert_eq!(denoise(Some(distant), center, None), Err(Refusal::NonAdjacent));
        let mismatched = Frame { index: 1, pixels: &[] };
        assert_eq!(denoise(None, center, Some(mismatched)), Err(Refusal::Layout));
        let invalid = Frame { index: 1, pixels: &[[f32::NAN; 3]] };
        assert_eq!(denoise(None, center, Some(invalid)), Err(Refusal::InvalidColor));
    }
}
