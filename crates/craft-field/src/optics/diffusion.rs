//! Separable symmetric exponential diffusion. The radius controls falloff, not
//! the number of taps. Zero outside the frame lets light leave the image.
use super::{Pixel, allocate, check};

type Rgb = [f32; 3];
const BAND: usize = 48;
const ZERO: Rgb = [0.0; 3];

/// Weight of the previous sample in each directional scan. Retain about 7% at radius.
pub fn diffusion_decay(radius: u8) -> f32 {
    (-8.0 / (3.0 * f32::from(radius.max(1)))).exp()
}

// Use the sRGB transfer as a reversible artistic response on the working
// channels. No conversion of primaries. Extrapolate for positive HDR values.
fn encode_exact(x: f32) -> f32 {
    if x <= 0.0031308 { 12.92 * x } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 }
}
fn decode_exact(x: f32) -> f32 {
    if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
}

/// Host-only response shared by the CPU and shader. The first 8193 entries
/// encode linear [0,1], the next 8193 decode [0,4]. Other values use the
/// analytic extension. No frame, profile or author data enters this table.
pub fn diffusion_response() -> &'static [f32] {
    static TABLE: std::sync::OnceLock<Vec<f32>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = Vec::with_capacity(16386);
        table.extend((0..=8192).map(|i| encode_exact(i as f32 / 8192.)));
        table.extend((0..=8192).map(|i| decode_exact(i as f32 / 2048.)));
        table
    })
}
#[inline]
fn lookup(t: f32, offset: usize) -> f32 {
    let index = t as usize;
    let first = index + offset;
    let table = diffusion_response();
    let lo = table[first];
    lo + (table[first + 1] - lo) * (t - index as f32)
}
#[inline]
fn encode(x: f32) -> f32 {
    if x < 1.0 {
        lookup(x * 8192., 0)
    } else if x == 1.0 {
        1.0
    } else {
        encode_exact(x)
    }
}
#[inline]
fn decode(x: f32) -> f32 {
    if x < 4.0 { lookup(x * 2048., 8193) } else { decode_exact(x) }
}
#[derive(Clone, Copy)]
pub(super) struct Diffusion {
    pub decay: f32,
    pub k: Rgb,
    pub threshold: f32,
    pub knee: f32,
    pub tint: Rgb,
    pub perceptual: bool,
}

#[inline]
fn scan(x: Rgb, prior: Rgb, q: f32) -> Rgb {
    std::array::from_fn(|c| (1.0 - q) * x[c] + q * prior[c])
}

impl Diffusion {
    #[inline]
    fn extract(self, p: Pixel) -> Rgb {
        let a = p[3];
        if a == 0.0 {
            return ZERO;
        }
        let color: Rgb = std::array::from_fn(|i| {
            let x = p[i].max(0.0);
            if self.perceptual { encode((x / a).min(65504.0)) * a } else { x }
        });
        let level = color[0] * self.k[0] + color[1] * self.k[1] + color[2] * self.k[2];
        if level <= 0.0 {
            return ZERO;
        }
        let delta = level - self.threshold * a;
        let soft = self.knee * a;
        let light = if soft > 0.0 && delta.abs() < soft { (delta + soft).powi(2) / (4.0 * soft) } else { delta.max(0.0) };
        let weight = (light / level).min(1.0);
        color.map(|v| v * weight)
    }

    fn horizontal(self, src: &[Pixel], dst: &mut [Rgb]) {
        let q = self.decay;
        let mut state = ZERO;
        for (x, &p) in dst.iter_mut().zip(src) {
            state = scan(self.extract(p), state, q);
            *x = state;
        }
        // The forward tail beyond the edge is a geometric series. Its
        // contribution fixes the reverse initial state, even for width 1.
        state = state.map(|v| v / (1.0 + q));
        let last = dst.len() - 1;
        dst[last] = state;
        for x in dst[..last].iter_mut().rev() {
            state = scan(*x, state, q);
            *x = state;
        }
    }

    #[inline]
    fn add(self, p: &mut Pixel, light: Rgb) {
        let a = p[3];
        if a == 0.0 {
            return;
        }
        for c in 0..3 {
            let t = light[c] * self.tint[c];
            if t <= 0.0 {
                continue;
            }
            let extra = if self.perceptual {
                let x = (p[c].max(0.0) / a).min(65504.0);
                (decode(encode(x) + t) - x).max(0.0)
            } else {
                t
            };
            p[c] += a * extra;
        }
    }

    pub fn apply(self, pixels: &mut [Pixel], w: usize, stop: &impl Fn() -> bool) -> Result<(), &'static str> {
        if self.tint == ZERO {
            return Ok(());
        }
        let h = pixels.len() / w;
        let q = self.decay;
        // Save only the causal state at each band boundary. Replay each band
        // once from that state before its reverse sweep. Rows still needed
        // by an earlier band have not been overwritten.
        let bands = h.div_ceil(BAND);
        let mut checkpoints = allocate((bands - 1) * w, ZERO)?;
        let mut rows = allocate(h.min(BAND) * w, ZERO)?;
        let mut state = allocate(w, ZERO)?;
        let mut back = allocate(w, ZERO)?;
        for (b, end) in checkpoints.chunks_exact_mut(w).enumerate() {
            for y in b * BAND..(b + 1) * BAND {
                check(stop)?;
                self.horizontal(&pixels[y * w..][..w], &mut rows[..w]);
                for (v, &x) in state.iter_mut().zip(&rows[..w]) {
                    *v = scan(x, *v, q);
                }
            }
            end.copy_from_slice(&state);
        }
        for b in (0..bands).rev() {
            let first = b * BAND;
            let count = BAND.min(h - first);
            if b == 0 {
                state.fill(ZERO);
            } else {
                state.copy_from_slice(&checkpoints[(b - 1) * w..][..w]);
            }
            for j in 0..count {
                check(stop)?;
                let row = &mut rows[j * w..][..w];
                self.horizontal(&pixels[(first + j) * w..][..w], row);
                for (v, x) in state.iter_mut().zip(row) {
                    *v = scan(*x, *v, q);
                    *x = *v;
                }
            }
            for j in (0..count).rev() {
                check(stop)?;
                let y = first + j;
                let target = &mut pixels[y * w..][..w];
                for ((v, &x), p) in back.iter_mut().zip(&rows[j * w..][..w]).zip(target) {
                    *v = if y == h - 1 { x.map(|k| k / (1.0 + q)) } else { scan(x, *v, q) };
                    self.add(p, *v);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_response_stays_close_to_the_analytic_transfer() {
        for i in 0..=65536 {
            let x = i as f32 / 65536.0;
            assert!((encode(x) - encode_exact(x)).abs() < 0.00001);
            assert!((decode(4.0 * x) - decode_exact(4.0 * x)).abs() < 0.00001);
        }
    }

    #[test]
    fn stripe_boundaries_match_direct_exponential_weights() {
        for (w, h, radius) in [(1, 1, 96), (7, 1, 3), (1, 49, 1), (5, 97, 12), (4, 144, 96)] {
            let q = diffusion_decay(radius);
            let src: Vec<Pixel> = (0..w * h)
                .map(|i| {
                    let a = (i % 5) as f32 / 4.;
                    [a * (i % 11) as f32 / 4., a * 0.8, a * 0.2, a]
                })
                .collect();
            for perceptual in [false, true] {
                let mut pixels = src.clone();
                let filter = Diffusion { decay: q, k: [0.2, 0.7, 0.1], threshold: 0.32, knee: 0.18, tint: [1.0, 0.2, 0.0], perceptual };
                filter.apply(&mut pixels, w, &|| false).unwrap();
                let norm = f64::from((1. - q) / (1. + q)).powi(2);
                let light: Vec<_> = src.iter().map(|p| filter.extract(*p)).collect();
                for (i, px) in pixels.iter().enumerate() {
                    let mut sum = [0.0; 3];
                    for (j, color) in light.iter().enumerate() {
                        let distance = (i % w).abs_diff(j % w) + (i / w).abs_diff(j / w);
                        let weight = norm * f64::from(q).powi(distance as i32);
                        for c in 0..3 {
                            sum[c] += f64::from(color[c]) * weight;
                        }
                    }
                    let mut expected = src[i];
                    filter.add(&mut expected, sum.map(|v| v as f32));
                    assert_eq!(src[i][3], px[3]);
                    assert_eq!(src[i][2], px[2]);
                    for c in 0..3 {
                        assert!((px[c] - expected[c]).abs() < 0.00002, "{w} x {h} · {i} · {px:?} != {expected:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn refuses_interrupted_sweeps_and_preserves_black_and_zero_alpha() {
        let filter = Diffusion { decay: diffusion_decay(12), k: [0.2, 0.7, 0.1], threshold: 0.5, knee: 0.0, tint: [2.; 3], perceptual: true };
        let mut pixels = vec![[0.; 4]; 200];
        filter.apply(&mut pixels, 2, &|| false).unwrap();
        assert!(pixels.iter().all(|p| *p == [0.; 4]));
        let calls = std::cell::Cell::new(0);
        assert!(
            filter
                .apply(&mut pixels, 2, &|| {
                    calls.set(calls.get() + 1);
                    calls.get() > 110
                })
                .is_err()
        );
        let mut p = [0.5, 0.1, 0.2, 1.0];
        filter.add(&mut p, [0.; 3]);
        assert_eq!(p, [0.5, 0.1, 0.2, 1.0]);
    }
}
