//! A convex aperture has one horizontal chord per scanline. A bounded ring of
//! highlight prefix sums makes each chord cost two reads, regardless of width.
use super::{Glow, Pixel, allocate, check, luma};

#[derive(Clone, Copy)]
struct Chord {
    dy: isize,
    left: isize,
    right: isize,
}

pub(super) struct Aperture {
    pub light: Glow,
    pub blades: u8,
    pub angle: f32,
    pub aspect: f32,
}

impl Aperture {
    fn footprint(&self) -> (Vec<Chord>, f64) {
        let r = isize::from(self.light.radius);
        let half = std::f64::consts::PI / f64::from(self.blades.max(1));
        let normals: Vec<_> = (0..self.blades)
            .map(|i| {
                let a = f64::from(self.angle).to_radians() + (2. * f64::from(i) + 1.) * half;
                (a.cos(), a.sin())
            })
            .collect();
        let edge = half.cos() + 1e-10;
        let mut lines = Vec::with_capacity((2 * r + 1) as usize);
        let mut area = 0;
        for dy in -r..=r {
            let y = dy as f64 / (r as f64 * f64::from(self.aspect));
            let inside = |dx: &isize| {
                let x = *dx as f64 / r as f64;
                if normals.is_empty() { x * x + y * y <= 1. + 1e-10 } else { normals.iter().all(|(u, v)| x * u + y * v <= edge) }
            };
            if let Some(lo) = (-r..=r).find(inside) {
                let hi = (lo..=r).rev().find(inside).unwrap_or(lo);
                lines.push(Chord { dy, left: -hi, right: 1 - lo });
                area += hi - lo + 1;
            }
        }
        (lines, 1. / area as f64)
    }

    fn prefix(&self, row: &[Pixel], k: [f32; 3], out: &mut [[f64; 3]]) -> bool {
        let mut sum = [0.; 3];
        for (&p, slot) in row.iter().zip(&mut out[1..]) {
            let level = luma(p, k);
            if p[3] > 0. && level > 0. {
                let delta = level - self.light.threshold * p[3];
                let span = self.light.knee * p[3];
                let light = if span > 0. && delta.abs() < span { (delta + span).powi(2) / (4. * span) } else { delta.max(0.) };
                let factor = f64::from((light / level).min(1.));
                for c in 0..3 {
                    sum[c] += f64::from(p[c].max(0.)) * factor;
                }
            }
            *slot = sum;
        }
        sum != [0.; 3]
    }

    pub fn apply(&self, pixels: &mut [Pixel], w: usize, k: [f32; 3], stop: &impl Fn() -> bool) -> Result<(), &'static str> {
        let tint = self.light.tint.map(|x| x * self.light.gain);
        if tint == [0.; 3] {
            return Ok(());
        }
        let h = pixels.len() / w;
        let r = usize::from(self.light.radius);
        let (chords, weight) = self.footprint();
        let rows = h.min(2 * r + 1);
        let mut ring = allocate(rows * (w + 1), [0.; 3])?;
        let mut active = allocate(rows, false)?;
        let mut sums = allocate(w, [0.; 3])?;
        for i in 0..h + r {
            check(stop)?;
            if i < h {
                let slot = i % rows;
                active[slot] = self.prefix(&pixels[i * w..][..w], k, &mut ring[slot * (w + 1)..][..w + 1]);
            }
            if i < r {
                continue;
            }
            let y = i - r;
            sums.fill([0.; 3]);
            let mut any = false;
            for &Chord { dy, left, right } in &chords {
                let Some(sy) = y.checked_add_signed(-dy).filter(|&sy| sy < h) else { continue };
                let slot = sy % rows;
                if !active[slot] {
                    continue;
                }
                any = true;
                let row = &ring[slot * (w + 1)..][..w + 1];
                let first = (-left).max(0) as usize;
                let last = w.saturating_sub((right - 1).max(0) as usize);
                let edge = |x: usize, sum: &mut [f64; 3]| {
                    let a = row[x.saturating_add_signed(left).min(w)];
                    let b = row[x.saturating_add_signed(right).min(w)];
                    for c in 0..3 {
                        sum[c] += b[c] - a[c];
                    }
                };
                if first >= last {
                    for (x, sum) in sums.iter_mut().enumerate() {
                        edge(x, sum);
                    }
                    continue;
                }
                for (x, sum) in sums[..first].iter_mut().enumerate() {
                    edge(x, sum);
                }
                let a = first.saturating_add_signed(left);
                let b = first.saturating_add_signed(right);
                for ((sum, l), u) in sums[first..last].iter_mut().zip(&row[a..]).zip(&row[b..]) {
                    for c in 0..3 {
                        sum[c] += u[c] - l[c];
                    }
                }
                for (x, sum) in sums[last..].iter_mut().enumerate() {
                    edge(last + x, sum);
                }
            }
            if any {
                for (p, sum) in pixels[y * w..][..w].iter_mut().zip(&sums) {
                    for c in 0..3 {
                        p[c] += p[3] * tint[c] * (sum[c] * weight) as f32;
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn iris(blades: u8) -> Aperture {
        Aperture { light: Glow { radius: 6, gain: 1., threshold: 0., knee: 0., tint: [1.; 3] }, blades, angle: 0., aspect: 1. }
    }
    #[test]
    fn aperture_preserves_impulse_energy_and_rotates_without_wrapping() {
        let draw = |shape: Aperture| {
            let mut p = vec![[0., 0., 0., 1.]; 17 * 17];
            p[8 * 17 + 8][0] = 1.;
            shape.apply(&mut p, 17, [1., 0., 0.], &|| false).unwrap();
            assert!((p.iter().map(|x| x[0]).sum::<f32>() - 2.).abs() < 1e-5);
            assert!(p.iter().all(|x| x[3] == 1. && x[1] == 0.));
            p
        };
        let a = draw(iris(3));
        let b = draw(Aperture { angle: 180., ..iris(3) });
        assert_eq!(a, b.into_iter().rev().collect::<Vec<_>>());
        assert_ne!(a, draw(iris(0)));
    }
    #[test]
    fn aperture_ring_matches_direct_convolution_on_edges_and_slivers() {
        for (w, h) in [(1, 22), (21, 1), (3, 17), (31, 27)] {
            for blades in [0, 3, 5, 12] {
                let iris = Aperture { angle: 33., aspect: 0.7, ..iris(blades) };
                let src: Vec<_> = (0..w * h).map(|i| if i % 5 == 0 { [0.; 4] } else { [(i % 13) as f32, 0., 0., 1.] }).collect();
                let mut actual = src.clone();
                iris.apply(&mut actual, w, [1., 0., 0.], &|| false).unwrap();
                let (chords, weight) = iris.footprint();
                for (i, p) in actual.iter().enumerate() {
                    let mut light = 0.;
                    for chord in &chords {
                        for dx in chord.left..chord.right {
                            if let Some(y) = (i / w).checked_add_signed(-chord.dy).filter(|&y| y < h)
                                && let Some(x) = (i % w).checked_add_signed(dx).filter(|&x| x < w)
                            {
                                light += f64::from(src[y * w + x][0]);
                            }
                        }
                    }
                    assert_eq!(p[0], src[i][0] + (light * weight) as f32 * src[i][3]);
                    assert_eq!(p[3], src[i][3]);
                }
                assert!(iris.apply(&mut actual, w, [1., 0., 0.], &|| true).is_err());
            }
        }
    }
}

#[test]
fn full_plane_reuse_matches_direct_strength_and_rejects_wrong_sizes() {
    use super::{Optics, Pass, Primaries};
    let full = Optics {
        version: 7,
        passes: vec![Pass::Aperture { radius: 9, threshold: 0.2, knee: 0.06, gain: 2., tint: [0.1, 1., 0.3], blades: 7, angle: 36., aspect: 0.5 }],
    }
    .bind(None, 1.2, 1.1, 1.)
    .unwrap();
    let read = |i: usize| {
        let v = (i % 37) as f32 / 37.;
        [v, v * v, 0.3, 0.8]
    };
    let processed = full.render(247, 97, 1., Primaries::DisplayP3, read, || false).unwrap();
    for strength in [0., 0.325, 1.] {
        let stack = full.clone().with_strength(strength).unwrap();
        let expected = stack.render(247, 97, 1., Primaries::DisplayP3, read, || false).unwrap();
        let mut original: Vec<_> = (0..processed.len()).map(read).collect();
        assert!(stack.mix_rendered(&mut original, &processed[1..], || false).is_err());
        assert!(stack.mix_rendered(&mut original, &processed, || true).is_err());
        stack.mix_rendered(&mut original, &processed, || false).unwrap();
        assert!(expected.iter().zip(original).all(|(a, b)| a.map(f32::to_bits) == b.map(f32::to_bits)));
    }
}
