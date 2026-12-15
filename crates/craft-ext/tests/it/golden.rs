use sha2::{Digest, Sha256};

type Pixel = [f32; 4];
const WHITE: Pixel = [1.; 4];
const GRAY: Pixel = [0.5, 0.5, 0.5, 1.];

fn weights(radius: i32, divisor: f32, sum_bits: u32) -> Vec<f32> {
    let mut taps: Vec<_> = (-radius..=radius).map(|i| f64::from(-((i * i) as f32) / divisor).exp() as f32).collect();
    let sum = taps.iter().fold(0f32, |s, w| s + w);
    assert_eq!(sum.to_bits(), sum_bits);
    for t in &mut taps {
        *t /= sum;
    }
    taps
}

fn impulse(taps: &[f32], cx: usize, cy: usize, color: Pixel, gain: f32) -> impl Fn(usize, usize) -> Pixel + '_ {
    let weight = move |distance: usize| taps.get(taps.len() / 2 + distance).copied().unwrap_or_default();
    move |x, y| {
        let mut light = color.map(|c| (c * weight(x.abs_diff(cx))) * weight(y.abs_diff(cy)));
        for c in &mut light[..3] {
            *c *= gain;
        }
        if (x, y) == (cx, cy) {
            light[3] *= 1. - color[3];
            for i in 0..4 {
                light[i] += color[i];
            }
        }
        light
    }
}

fn plane(id: &str, n: usize, pixel: impl Fn(usize, usize) -> Pixel) -> String {
    let mut hash = Sha256::new();
    for y in 0..n {
        for x in 0..n {
            for c in pixel(x, y) {
                hash.update(c.to_le_bytes());
            }
        }
    }
    let mut digest = String::new();
    use std::fmt::Write;
    for byte in hash.finalize() {
        write!(digest, "{byte:02x}").unwrap();
    }
    format!("{digest}  {id}\n")
}

fn reference() -> String {
    let q = weights(72, 1152., 0x427007b4);
    let h = weights(36, 288., 0x41f01262);
    let threshold = impulse(&q, 80, 80, [0.8, 0.8, 0.8, 1.], 1.);
    let full = impulse(&q, 79, 80, WHITE, 1.);
    let low = impulse(&q, 79, 80, WHITE, 0.5);
    let green = impulse(&q, 79, 80, [0.5, 1., 0., 1.], 1.);
    let half = impulse(&h, 40, 40, [0.25; 4], 1.);
    assert_eq!(threshold(81, 80).map(f32::to_bits), [0x3968c1a0, 0x3968c1a0, 0x3968c1a0, 0x39917904]);
    assert_eq!(full(80, 80).map(f32::to_bits), [0x39917904; 4]);
    assert_eq!(low(80, 80).map(f32::to_bits), [0x39117904, 0x39117904, 0x39117904, 0x39917904]);
    assert_eq!(green(80, 80).map(f32::to_bits), [0x39117904, 0x39917904, 0, 0x39917904]);
    assert_eq!(half(40, 40).map(f32::to_bits), [0x3e802463, 0x3e802463, 0x3e802463, 0x3e801b4a]);
    assert_eq!(half(77, 40), [0.; 4]);

    let span = |pos: usize| &q[72usize.saturating_sub(pos)..=72 + (160 - pos).min(72)];
    let row: Vec<f32> = (0..161).map(|x| span(x).iter().sum()).collect();
    let white = |x: usize, y| {
        let blur = span(y).iter().fold(0., |s, w| s + w * row[x]);
        let rgb = 1. + blur;
        [rgb, rgb, rgb, 1.]
    };
    let stripe = |x: usize, y: usize| {
        let b = row[x] * q.get(72 + y).copied().unwrap_or_default();
        if y == 0 { [1. + b, 1. + b, 1. + b, 1.] } else { [b; 4] }
    };
    assert_eq!(row[80].to_bits(), 0x3f800001);
    assert_eq!(white(80, 80).map(f32::to_bits), [0x40000001, 0x40000001, 0x40000001, 0x3f800000]);
    assert_eq!(stripe(80, 72).map(f32::to_bits), [0x39421e96; 4]);
    assert_eq!(stripe(80, 73), [0.; 4]);
    [
        plane("ZF", 161, |x, y| match (x, y) {
            (80, 80) => WHITE,
            (81, 80) => [0.5, 0., 0., 1.],
            _ => [0.; 4],
        }),
        plane("ZH", 81, |x, y| if (x, y) == (40, 40) { [0.25; 4] } else { [0.; 4] }),
        plane("CH", 4, |_, _| GRAY),
        plane("T", 161, threshold),
        plane("T-low", 161, |x, y| if (x, y) == (80, 80) { GRAY } else { [0.; 4] }),
        plane("IF", 161, full),
        plane("IF-half-gain", 161, low),
        plane("IF-R", 161, |x, y| if (x, y) == (79, 80) { [1., 0.5, 0., 1.] } else { [0.; 4] }),
        plane("IF-G", 161, green),
        plane("IH", 81, half),
        plane("W", 161, white),
        plane("S", 161, stripe),
    ]
    .concat()
}

#[test]
fn glow_a_matches_r2_paper_vectors_and_analytic_planes() {
    assert_eq!(include_str!("../../src/glow-a.sha256"), reference());
}
