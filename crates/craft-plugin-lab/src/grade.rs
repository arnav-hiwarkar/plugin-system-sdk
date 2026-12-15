#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PremultipliedLinearRec709(pub [f32; 4]);

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    InvalidColor,
    InvalidMatrix,
}

pub const IDENTITY: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

const SHOULDER_KNEE: f64 = 0.75;

pub fn grade(pixel: PremultipliedLinearRec709, matrix: [[f32; 3]; 3]) -> Result<PremultipliedLinearRec709, Refusal> {
    let PremultipliedLinearRec709([r, g, b, alpha]) = pixel;
    if !(0.0..=1.0).contains(&alpha) || ![r, g, b].into_iter().all(|v| (0.0..=f32::MAX).contains(&v)) {
        return Err(Refusal::InvalidColor);
    }
    if !matrix.iter().flatten().all(|v| (-4.0..=4.0).contains(v)) {
        return Err(Refusal::InvalidMatrix);
    }
    if alpha == 0.0 {
        return Ok(PremultipliedLinearRec709([0.0; 4]));
    }

    let coverage = f64::from(alpha);
    let linear = [r, g, b].map(|v| f64::from(v) / coverage);
    let graded = matrix.map(|row| row.into_iter().zip(linear).map(|(coefficient, channel)| f64::from(coefficient) * channel).sum::<f64>().max(0.0));
    let peak = graded.into_iter().fold(0.0, f64::max);
    let scale = if peak > SHOULDER_KNEE {
        let excess = peak - SHOULDER_KNEE;
        let headroom = 1.0 - SHOULDER_KNEE;
        let rolled = SHOULDER_KNEE + headroom * (excess / (headroom + excess));
        rolled / peak
    } else {
        1.0
    };
    let [r, g, b] = graded.map(|channel| (channel * scale * coverage) as f32);
    Ok(PremultipliedLinearRec709([r, g, b, alpha]))
}

pub fn demo() -> String {
    let source = PremultipliedLinearRec709([2.0, 0.75, 0.5, 0.5]);
    let warm = [[1.0, 0.1, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 0.8]];
    match grade(source, warm) {
        Ok(PremultipliedLinearRec709([r, g, b, alpha])) => format!(
            "Linear Rec.709 grade: straight red {:.3} → {:.3}, output RGB [{r:.3}, {g:.3}, {b:.3}] premultiplied at alpha {alpha:.3}",
            source.0[0] / source.0[3],
            r / alpha,
        ),
        Err(error) => format!("Linear Rec.709 grade refused: {error:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrix_mixes_channels_at_low_levels_and_floors_negative_channels() {
        let source = PremultipliedLinearRec709([0.2, 0.4, 0.1, 1.0]);
        let matrix = [[1.0, 0.5, 0.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 1.0]];
        let graded = grade(source, matrix).unwrap().0;
        assert!(graded[0] > source.0[0]);
        assert_eq!(graded[0], graded[1]);
        assert_eq!(graded[2], 0.0);
        assert_eq!(grade(PremultipliedLinearRec709([0.0, 0.0, 0.0, 1.0]), matrix).unwrap().0, [0.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn shoulder_keeps_rgb_ratios_and_orders_hdr_peaks() {
        let mid = grade(PremultipliedLinearRec709([1.0, 0.5, 0.25, 1.0]), IDENTITY).unwrap().0;
        let high = grade(PremultipliedLinearRec709([4.0, 2.0, 1.0, 1.0]), IDENTITY).unwrap().0;
        assert!(mid[0] < high[0] && high[0] < 1.0);
        assert!((high[1] / high[0] - 0.5).abs() < 1e-6);
        assert!((high[2] / high[0] - 0.25).abs() < 1e-6);
    }

    #[test]
    fn coverage_is_preserved_and_transparent_rgb_clears() {
        let opaque = grade(PremultipliedLinearRec709([4.0, 2.0, 0.5, 1.0]), IDENTITY).unwrap().0;
        let partial = grade(PremultipliedLinearRec709([1.0, 0.5, 0.125, 0.25]), IDENTITY).unwrap().0;
        assert_eq!(partial, opaque.map(|channel| channel * 0.25));
        let hidden = grade(PremultipliedLinearRec709([1.0, 2.0, 3.0, 0.0]), IDENTITY).unwrap();
        assert_eq!(hidden.0, [0.0; 4]);
        let alpha = f32::from_bits(1);
        let extreme = grade(PremultipliedLinearRec709([f32::MAX, 0.0, 0.0, alpha]), IDENTITY).unwrap().0;
        assert_eq!(extreme, [alpha, 0.0, 0.0, alpha]);
    }

    #[test]
    fn refuses_invalid_color_and_matrix() {
        assert_eq!(grade(PremultipliedLinearRec709([f32::INFINITY, 0.0, 0.0, 1.0]), IDENTITY), Err(Refusal::InvalidColor));
        assert_eq!(grade(PremultipliedLinearRec709([0.0, 0.0, 0.0, 1.1]), IDENTITY), Err(Refusal::InvalidColor));
        assert_eq!(grade(PremultipliedLinearRec709([0.0, 0.0, 0.0, 1.0]), [[f32::NAN; 3]; 3]), Err(Refusal::InvalidMatrix));
    }
}
