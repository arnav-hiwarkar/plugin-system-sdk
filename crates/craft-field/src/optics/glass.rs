//! Outward-only sampling needs one row or a bounded band instead of a second image.
//! Fixed-point positions keep the CPU and host shader on the same texel grid.
use super::{Pixel, allocate, check};

#[cfg(feature = "parallel-optics")]
use rayon::prelude::*;

// Keep cancellation on the invoking thread. Even for panoramas, finish or
// discard each band before letting any worker observe the next source band.
#[cfg(feature = "parallel-optics")]
fn rows_per_band(len: usize, w: usize) -> usize {
    if len >= 262_144 && w >= 256 && rayon::current_num_threads() > 1 { (65_536 / w).max(1) } else { 1 }
}

fn sample(src: &[Pixel], w: i32, h: i32, at: [i32; 2], c: usize, alpha: f32) -> f32 {
    let [x, y] = at.map(|v| v >> 13);
    if x < -1 || y < -1 || x >= w || y >= h {
        return 0.;
    }
    let [u, v] = at.map(|n| (n & 8191) as f32 * (1. / 8192.));
    if x >= 0 && x + 1 < w && y >= 0 && y + 1 < h {
        let i = (y * w + x) as usize;
        let j = i + w as usize;
        let bilinear = |channel: usize| {
            let top = src[i][channel] * (1. - u) + src[i + 1][channel] * u;
            let bottom = src[j][channel] * (1. - u) + src[j + 1][channel] * u;
            top * (1. - v) + bottom * v
        };
        let color = bilinear(c);
        if alpha == 1. {
            return color;
        }
        let cover = bilinear(3);
        return if cover > alpha { color * (alpha / cover) } else { color };
    }
    sample_border(src, w, h, [x, y], [u, v], c, alpha)
}

fn sample_border(src: &[Pixel], w: i32, h: i32, [x, y]: [i32; 2], [u, v]: [f32; 2], c: usize, alpha: f32) -> f32 {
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
        #[cfg(feature = "parallel-optics")]
        {
            let rows = rows_per_band(pixels.len(), w);
            if rows > 1 {
                check(stop)?;
                // Fall back to one row if the extra band does not fit.
                if let Ok(mut band) = allocate(rows * w, [0.; 4]) {
                    return self.bands(pixels, w, &mut band, stop);
                }
            }
        }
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

    #[cfg(feature = "parallel-optics")]
    fn bands(self, pixels: &mut [Pixel], w: usize, band: &mut [Pixel], stop: &impl Fn() -> bool) -> Result<(), &'static str> {
        let h = pixels.len() / w;
        let n = band.len() / w;
        // Finish all reads against an immutable source, then commit this
        // band. Displacement never points back toward an earlier band.
        let mut render = |first: usize, end: usize| {
            check(stop)?;
            let rows = &mut band[..(end - first) * w];
            rows.par_chunks_exact_mut(w).enumerate().for_each(|(i, dst)| {
                self.row(pixels, dst, (first + i) as i32);
            });
            pixels[first * w..end * w].copy_from_slice(rows);
            Ok::<(), &'static str>(())
        };
        let center = h / 2;
        for end in (1..=center).rev().step_by(n) {
            render(end.saturating_sub(n), end)?;
        }
        for first in (center..h).step_by(n) {
            render(first, (first + n).min(h))?;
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
    let render = |y: usize, row: &mut [Pixel]| {
        let row_seed = seed ^ ((y / cell) as u32).wrapping_mul(0x85ebca6b);
        for (x, block) in row.chunks_mut(cell).enumerate() {
            let key = row_seed ^ (x as u32).wrapping_mul(0x9e3779b9);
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
    };
    #[cfg(feature = "parallel-optics")]
    {
        let n = rows_per_band(pixels.len(), w);
        if n > 1 {
            for (b, band) in pixels.chunks_mut(n * w).enumerate() {
                check(stop)?;
                band.par_chunks_exact_mut(w).enumerate().for_each(|(i, row)| render(b * n + i, row));
            }
            return check(stop);
        }
    }
    for (y, row) in pixels.chunks_exact_mut(w).enumerate() {
        check(stop)?;
        render(y, row);
    }
    check(stop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interior_lens_matches_checked_taps_at_fixed_point_boundaries() {
        let src = [[-0.0, 0.25, -1., 1.], [0.25, 0.5, 1., 0.75], [0.; 4], [4., -0.125, 3., 1.], [2., 0.5, 0.125, 1.], [1., -0.25, 0.75, 1.]];
        for x in [0, 1] {
            for u in [0, 1, 4095, 4096, 8191] {
                for v in [0, 1, 3167, 8191] {
                    for alpha in [0.25, 0.99999994, 1.] {
                        for c in 0..3 {
                            let expected = sample_border(&src, 3, 2, [x, 0], [u as f32 / 8192., v as f32 / 8192.], c, alpha);
                            let actual = sample(&src, 3, 2, [(x << 13) + u, v], c, alpha);
                            assert_eq!(actual.to_bits(), expected.to_bits());
                        }
                    }
                }
            }
        }
    }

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

    #[cfg(feature = "parallel-optics")]
    #[test]
    fn optical_bands_match_scalar_bits_and_stop_on_the_caller() {
        use std::cell::Cell;
        let (w, h) = (1019, 301);
        let source: Vec<_> = (0..w * h)
            .map(|i| {
                let a = (i % 9) as f32 * 0.125;
                [a * (i % 17) as f32, -a, 0.4 * a, a]
            })
            .collect();
        let exercise = |threads| {
            rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap().install(|| {
                let mut frame = source.clone();
                let lens = Lens { bend: 0.72, fringe: 0.43, shade: 0.85 };
                lens.apply(&mut frame, w, &|| false).unwrap();
                grain(&mut frame, w, 0.1, 0.3, 7, 123, &|| false).unwrap();
                if threads > 1 {
                    let calls = Cell::new(0);
                    let cancel = || {
                        calls.set(calls.get() + 1);
                        calls.get() >= 3
                    };
                    let mut copy = source.clone();
                    assert!(lens.apply(&mut copy, w, &cancel).is_err());
                    assert_eq!(calls.get(), 3);
                    calls.set(0);
                    assert!(grain(&mut copy, w, 0.1, 0.3, 7, 123, &cancel).is_err());
                    assert_eq!(calls.get(), 3);
                }
                frame
            })
        };
        let serial = exercise(1);
        let parallel = exercise(3);
        for (a, b) in serial.iter().zip(parallel) {
            assert_eq!(a.map(f32::to_bits), b.map(f32::to_bits));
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
