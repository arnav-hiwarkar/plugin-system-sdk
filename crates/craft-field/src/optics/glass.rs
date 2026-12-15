//! Outward-only barrel sampling allows in-place rendering with one scratch row.
//! Fixed-point positions keep the CPU and host shader on the same texel grid.
use super::{Pixel, allocate, check};

fn sample(src: &[Pixel], w: i32, h: i32, at: [i32; 2], c: usize, alpha: f32) -> f32 {
    let [x, y] = at.map(|v| v >> 13);
    if x < -1 || y < -1 || x >= w || y >= h {
        return 0.;
    }
    let [u, v] = at.map(|n| (n & 8191) as f32 * (1. / 8192.));
    let tap = |i: i32, j: i32| {
        if i < 0 || i >= w || j < 0 || j >= h { [0.; 4] } else { src[(j * w + i) as usize] }
    };
    let [a, b, d, e] = [tap(x, y), tap(x + 1, y), tap(x, y + 1), tap(x + 1, y + 1)];
    let bilinear = |i: usize| {
        let top = a[i] * (1. - u) + b[i] * u;
        let bottom = d[i] * (1. - u) + e[i] * u;
        top * (1. - v) + bottom * v
    };
    // Treat missing areas as black. Never amplify low coverage or copy a
    // more opaque neighbor's unattenuated light through a feathered edge.
    let cover = bilinear(3);
    let color = bilinear(c);
    if cover > alpha { color * (alpha / cover) } else { color }
}

#[derive(Clone, Copy)]
pub(super) struct Lens {
    pub bend: f32,
    pub fringe: f32,
    pub shade: f32,
}

impl Lens {
    fn row(self, src: &[Pixel], dst: &mut [Pixel], y: i32) {
        let w = dst.len() as i32;
        let h = src.len() as i32 / w;
        let dy = 2 * y + 1 - h;
        let ny = (dy.abs() << 12) / h;
        let bend = (self.bend * 2048.).round() as i32;
        let fringe = (self.fringe * 128.).round() as i32;
        for (i, out) in dst.iter_mut().enumerate() {
            let x = i as i32;
            let p = src[(y * w + x) as usize];
            *out = p;
            if p[3] == 0. {
                continue;
            }
            let dx = 2 * x + 1 - w;
            let nx = (dx.abs() << 12) / w;
            let r2 = (nx * nx + ny * ny + 4096) >> 13;
            let gain = 1. - self.shade * (r2 as f32 * (1. / 4096.));
            for c in 0..3 {
                let k = ((bend + c as i32 * fringe) * r2 + 2048) >> 12;
                let pos = [(x << 13) + dx * k, (y << 13) + dy * k];
                out[c] = gain * if k == 0 { p[c] } else { sample(src, w, h, pos, c, p[3]) };
            }
        }
    }

    pub(super) fn apply(self, pixels: &mut [Pixel], w: usize, stop: &impl Fn() -> bool) -> Result<(), &'static str> {
        if self.bend == 0. && self.fringe == 0. && self.shade == 0. {
            return Ok(());
        }
        let h = pixels.len() / w;
        let mut row = allocate(w, [0.; 4])?;
        // Each displaced y is either unchanged or further from the center.
        // Taps of weight zero can touch a completed row but never contribute.
        for y in (0..h / 2).rev().chain(h / 2..h) {
            check(stop)?;
            self.row(pixels, &mut row, y as i32);
            pixels[y * w..][..w].copy_from_slice(&row);
        }
        check(stop)
    }
}

fn noise(mut n: u32) -> f32 {
    n ^= n >> 16;
    n = n.wrapping_mul(0x7feb352d);
    n ^= n >> 15;
    n = n.wrapping_mul(0x846ca68b);
    n ^= n >> 16;
    ((n >> 16) as f32 - 32767.5) * (1. / 32768.)
}

pub(super) fn grain(
    pixels: &mut [Pixel],
    w: usize,
    amount: f32,
    chroma: f32,
    cell: usize,
    seed: u32,
    stop: &impl Fn() -> bool,
) -> Result<(), &'static str> {
    if amount == 0. {
        return Ok(());
    }
    for (y, row) in pixels.chunks_exact_mut(w).enumerate() {
        check(stop)?;
        for (x, block) in row.chunks_mut(cell).enumerate() {
            let key = seed ^ (x as u32).wrapping_mul(0x9e3779b9) ^ ((y / cell) as u32).wrapping_mul(0x85ebca6b);
            let mono = noise(key);
            let delta = [1u32, 2, 3].map(|i| {
                let color = noise(key ^ i.wrapping_mul(0xc2b2ae35));
                (mono + (color - mono) * chroma) * amount
            });
            for p in block {
                for c in 0..3 {
                    p[c] += p[3] * delta[c];
                }
            }
        }
    }
    check(stop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_place_lens_matches_an_immutable_frame_at_every_edge() {
        for (w, h) in [(1, 1), (1, 13), (16, 1), (64, 90), (97, 55), (1024, 9)] {
            let source: Vec<Pixel> = (0..w * h)
                .map(|i| {
                    let a = (i % 5) as f32 * 0.25;
                    [a * (i % 19) as f32, -a, a * 0.2, a]
                })
                .collect();
            for (bend, fringe, shade) in [(0., 0., 0.), (0., 1., 0.), (1., 1., 1.), (0.12, 0.3, 0.8)] {
                let lens = Lens { bend, fringe, shade };
                let mut expected = source.clone();
                for (y, row) in expected.chunks_exact_mut(w).enumerate() {
                    lens.row(&source, row, y as i32);
                }
                let mut actual = source.clone();
                lens.apply(&mut actual, w, &|| false).unwrap();
                assert!(actual == expected);
                for (old, new) in source.iter().zip(actual) {
                    assert_eq!(old[3], new[3]);
                    if old[3] == 0. || (bend == 0. && fringe == 0. && shade == 0.) {
                        assert_eq!(*old, new);
                    }
                }
            }
        }
    }

    #[test]
    fn grain_repeats_and_observes_alpha_seed_and_stop() {
        let apply = |seed| {
            let mut p = vec![[0., 0., 0., 0.25]; 64];
            p[0] = [0.; 4];
            grain(&mut p, 8, 0.1, 0., 3, seed, &|| false).unwrap();
            assert_eq!(p[0], [0.; 4]);
            assert_eq!(p[1], p[10]);
            assert_eq!(p[1][0], p[1][2]);
            assert!(p.iter().all(|q| q[0].abs() <= 0.025));
            p
        };
        assert_eq!(apply(1), apply(1));
        let mut p = apply(u32::MAX);
        assert_ne!(apply(1), p);
        assert!(grain(&mut p, 8, 0.1, 1., 1, 0, &|| true).is_err());
        assert!(Lens { bend: 0.1, fringe: 0., shade: 0. }.apply(&mut p, 8, &|| true).is_err());
    }
}
