//! CPU reference for two pointwise operations. Plan once before requesting pixels.
//! Bind each source slot to a frozen native handle. Indices are signed, integral
//! presentation frames in that slot's clock, after host retiming. A wipe can
//! straddle a cut. Restoration never borrows from another shot.
//!
//! All inputs share a top-left, tightly packed full-frame grid, working primaries
//! and linear associated RGBA32F. The host resolves aspect and proxy scaling.
//! Mask bytes mix the result over outgoing/current exactly once (255 = full).
//! A declared mask is required even for identity. Its contents never drive reads.
//! Only a successful render returns pixels. No history or mutable source state.
use serde::{Deserialize, Serialize};

pub type Pixel = [f32; 4];

/// Distinct even when both sides of the edit use the same frame number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Outgoing,
    Incoming,
    Shot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Read {
    pub slot: Slot,
    pub index: i64,
}

pub struct Frame<'a> {
    pub read: Read,
    pub pixels: &'a [Pixel],
}

/// The same layout applies to all source slices, mask and output.
#[derive(Clone, Copy, Debug)]
pub struct Grid {
    pub width: usize,
    pub height: usize,
    pub masked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wipe {
    /// Full smooth edge width in fractions of projected travel, [0.000001, 1].
    pub softness: f32,
    /// Signed horizontal offset from top to bottom in frame widths, [-1, 1].
    pub slant: f32,
    /// Mirror the sweep horizontally without exchanging the source roles.
    pub reverse: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Restore {
    /// Minimum excursion from both neighbors in associated linear RGB.
    pub threshold: f32,
    /// Maximum neighbor disagreement, strictly less than threshold.
    pub tolerance: f32,
    /// Fraction of the repair to apply, [0, 1].
    pub strength: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Parameters,
    Extent,
    ShotBounds,
    Inputs,
    PixelRange,
    Allocation,
    Cancelled,
}

#[derive(Clone, Copy, Debug)]
enum Kernel {
    Copy,
    Sweep(Wipe, f32),
    Repair(Restore),
}

/// Private construction keeps the kernel and source contract together.
#[derive(Debug)]
pub struct Plan {
    grid: Grid,
    reads: Vec<Read>,
    kernel: Kernel,
}

impl Wipe {
    pub fn validate(self) -> Result<(), Error> {
        if !((0.000001..=1.0).contains(&self.softness) && (-1.0..=1.0).contains(&self.slant)) {
            return Err(Error::Parameters);
        }
        Ok(())
    }

    /// Progress is normalized edit time. The incoming endpoint still needs
    /// outgoing pixels when there is a mask. No implicit clock arithmetic.
    pub fn plan(self, grid: Grid, outgoing: i64, incoming: i64, progress: f32) -> Result<Plan, Error> {
        self.validate()?;
        grid.check()?;
        if !(0.0..=1.0).contains(&progress) {
            return Err(Error::Parameters);
        }
        let a = Read { slot: Slot::Outgoing, index: outgoing };
        let b = Read { slot: Slot::Incoming, index: incoming };
        // The affine sweep reaches its extrema at opposite pixel centers.
        let last = grid.width * grid.height - 1;
        let first_corner = if self.reverse { grid.width - 1 } else { 0 } + if self.slant > 0.0 { last + 1 - grid.width } else { 0 };
        let near = self.position(grid, first_corner);
        let far = self.position(grid, last - first_corner);
        let (reads, kernel) = if self.weight(progress, near) == 0.0 {
            (vec![a], Kernel::Copy)
        } else if !grid.masked && self.weight(progress, far) == 1.0 {
            (vec![b], Kernel::Copy)
        } else {
            (vec![a, b], Kernel::Sweep(self, progress))
        };
        Ok(Plan { grid, reads, kernel })
    }

    fn weight(self, progress: f32, position: f64) -> f32 {
        let width = f64::from(self.softness);
        let t = ((f64::from(progress) * (1.0 + width) - position) / width).clamp(0.0, 1.0);
        (t * t * (3.0 - 2.0 * t)) as f32
    }

    fn position(self, grid: Grid, i: usize) -> f64 {
        let x = i % grid.width;
        let y = i / grid.width;
        let x = if self.reverse { grid.width - 1 - x } else { x };
        let y = if self.slant > 0.0 { grid.height - 1 - y } else { y };
        let slope = f64::from(self.slant.abs());
        ((x as f64 + 0.5) / grid.width as f64 + slope * ((y as f64 + 0.5) / grid.height as f64)) / (1.0 + slope)
    }
}

impl Restore {
    pub fn validate(self) -> Result<(), Error> {
        if !(0.0 <= self.tolerance && self.tolerance < self.threshold && self.threshold <= 131008.0 && (0.0..=1.0).contains(&self.strength)) {
            return Err(Error::Parameters);
        }
        Ok(())
    }

    /// Inclusive shot bounds. An incomplete window or zero strength passes
    /// current through. Interior reads are ordered current, previous, next.
    pub fn plan(self, grid: Grid, current: i64, first: i64, last: i64) -> Result<Plan, Error> {
        self.validate()?;
        grid.check()?;
        if !(first..=last).contains(&current) {
            return Err(Error::ShotBounds);
        }
        let shot = |index| Read { slot: Slot::Shot, index };
        let (reads, kernel) = if first == current || last == current || self.strength == 0.0 {
            (vec![shot(current)], Kernel::Copy)
        } else {
            (vec![shot(current), shot(current - 1), shot(current + 1)], Kernel::Repair(self))
        };
        Ok(Plan { grid, reads, kernel })
    }

    // Preserve matte edges and motion. Only replace channels that spike or
    // dip relative to both neighbors. No spatial or motion compensation.
    fn repair(self, mut center: Pixel, prev: Pixel, next: Pixel, coverage: f32) -> Pixel {
        if center[3] != prev[3] || center[3] != next[3] || (0..3).any(|c| (prev[c] - next[c]).abs() > self.tolerance) {
            return center;
        }
        for c in 0..3 {
            let a = center[c] - prev[c];
            let b = center[c] - next[c];
            if a.is_sign_positive() == b.is_sign_positive() && a.abs().min(b.abs()) >= self.threshold {
                center[c] = mix(center[c], (prev[c] + next[c]) * 0.5, coverage * self.strength);
            }
        }
        center
    }
}

impl Grid {
    fn check(self) -> Result<(), Error> {
        if !(1..=16384).contains(&self.width) || !(1..=16384).contains(&self.height) || self.width * self.height > 4096 * 2160 {
            return Err(Error::Extent);
        }
        Ok(())
    }
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    if t == 0.0 || a == b {
        a
    } else if t == 1.0 {
        b
    } else {
        (f64::from(a) + (f64::from(b) - f64::from(a)) * f64::from(t)) as f32
    }
}

impl Plan {
    pub fn reads(&self) -> &[Read] {
        &self.reads
    }

    /// Payload bytes for all inputs, mask and one output. The host budgets
    /// allocator overhead, concurrent work and its own retained buffers.
    pub fn live_bytes(&self) -> usize {
        self.grid.width * self.grid.height * ((self.reads.len() + 1) * std::mem::size_of::<Pixel>() + usize::from(self.grid.masked))
    }

    /// Supply exactly the ordered reads, including their original tags.
    pub fn render(&self, frames: &[Frame<'_>], mask: Option<&[u8]>, stop: &dyn Fn() -> bool) -> Result<Vec<Pixel>, Error> {
        let count = self.grid.width * self.grid.height;
        if mask.map(<[u8]>::len) != self.grid.masked.then_some(count)
            || frames.len() != self.reads.len()
            || frames.iter().zip(&self.reads).any(|(f, r)| f.read != *r || f.pixels.len() != count)
        {
            return Err(Error::Inputs);
        }
        let check = || {
            if stop() { Err(Error::Cancelled) } else { Ok(()) }
        };
        check()?;
        let mut result = Vec::new();
        result.try_reserve_exact(count).map_err(|_| Error::Allocation)?;
        for i in 0..count {
            if i != 0 && i % 1024 == 0 {
                check()?;
            }
            for frame in frames {
                let p = frame.pixels[i];
                if !(0.0..=1.0).contains(&p[3]) || p[..3].iter().any(|v| !(-65504.0..=65504.0).contains(v) || (p[3] == 0.0 && *v != 0.0)) {
                    return Err(Error::PixelRange);
                }
            }
            let base = frames[0].pixels[i];
            let coverage = mask.map_or(1.0, |m| f32::from(m[i]) / 255.0);
            let pixel = match self.kernel {
                Kernel::Copy => base,
                Kernel::Sweep(wipe, progress) => {
                    let t = coverage * wipe.weight(progress, wipe.position(self.grid, i));
                    let incoming = frames[1].pixels[i];
                    let mut p = std::array::from_fn(|c| mix(base[c], incoming[c], t));
                    if p[3] == 0.0 {
                        p = [0.0; 4];
                    }
                    p
                }
                Kernel::Repair(effect) => effect.repair(base, frames[1].pixels[i], frames[2].pixels[i], coverage),
            };
            result.push(pixel);
        }
        check()?;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    const GRID: Grid = Grid { width: 1, height: 1, masked: false };
    const WIPE: Wipe = Wipe { softness: 0.5, slant: 0.5, reverse: false };
    const FIX: Restore = Restore { threshold: 1.0, tolerance: 0.25, strength: 1.0 };
    const A: Pixel = [-2.0, 4.0, 0.5, 0.5];
    const B: Pixel = [2.0, 0.0, 0.0, 1.0];

    #[test]
    fn endpoints_request_only_required_roles() {
        for (progress, slot, pixel) in [(0.0, Slot::Outgoing, A), (1.0, Slot::Incoming, B)] {
            let plan = WIPE.plan(GRID, 7, 7, progress).unwrap();
            let read = Read { slot, index: 7 };
            assert_eq!(plan.reads(), &[read]);
            assert_eq!(plan.render(&[Frame { read, pixels: &[pixel] }], None, &|| false).unwrap(), [pixel]);
        }
        let plan = WIPE.plan(Grid { masked: true, width: 3, ..GRID }, 9, -2, 1.0).unwrap();
        let frames = [
            Frame { read: Read { slot: Slot::Outgoing, index: 9 }, pixels: &[A; 3] },
            Frame { read: Read { slot: Slot::Incoming, index: -2 }, pixels: &[B; 3] },
        ];
        assert_eq!(plan.live_bytes(), 3 * (3 * 16 + 1));
        assert_eq!(plan.render(&frames, None, &|| false), Err(Error::Inputs));
        let out = plan.render(&frames, Some(&[0, 51, 255]), &|| false).unwrap();
        assert_eq!((out[0], out[2]), (A, B));
        assert!((out[1][0] + 1.2).abs() < 1e-6);
        assert!((out[1][3] - 0.6).abs() < 1e-6);
    }

    #[test]
    fn slanted_soft_edge_mirrors_without_swapping_handles() {
        let render = |reverse| {
            let plan = Wipe { reverse, ..WIPE }.plan(Grid { width: 3, height: 2, masked: false }, 1, 2, 0.5).unwrap();
            let frames = [Frame { read: plan.reads()[0], pixels: &[A; 6] }, Frame { read: plan.reads()[1], pixels: &[B; 6] }];
            plan.render(&frames, None, &|| false).unwrap()
        };
        let forward = render(false);
        assert!(A[0] < forward[1][0] && forward[1][0] < forward[4][0] && forward[4][0] < B[0]);
        assert_eq!(render(true), [forward[2], forward[1], forward[0], forward[5], forward[4], forward[3]]);
    }

    #[test]
    fn cut_edges_and_singletons_never_fetch_neighbors() {
        for (index, first, last) in [(i64::MIN, i64::MIN, 0), (i64::MAX, 0, i64::MAX), (5, 5, 5)] {
            let plan = FIX.plan(GRID, index, first, last).unwrap();
            assert_eq!(plan.reads(), &[Read { slot: Slot::Shot, index }]);
            assert_eq!(plan.render(&[Frame { read: plan.reads()[0], pixels: &[A] }], None, &|| false).unwrap(), [A]);
        }
        assert!(matches!(FIX.plan(GRID, 0, 1, 4), Err(Error::ShotBounds)));
        assert!(matches!(FIX.plan(GRID, 2, 3, 1), Err(Error::ShotBounds)));
    }

    #[test]
    fn repair_only_isolated_excursions_with_stable_matte_and_neighbors() {
        let plan = FIX.plan(Grid { width: 4, masked: true, ..GRID }, 0, -1, 1).unwrap();
        let shot = |index| Read { slot: Slot::Shot, index };
        let donor = [2.0, 0.0, 0.0, 0.5];
        let frames = [
            Frame { read: shot(0), pixels: &[A; 4] },
            Frame { read: shot(-1), pixels: &[donor; 4] },
            Frame { read: shot(1), pixels: &[donor, B, A, donor] },
        ];
        let mask = Some(&[255, 255, 255, 51][..]);
        let out = plan.render(&frames, mask, &|| false).unwrap();
        assert_eq!(out[0], [2.0, 0.0, 0.5, 0.5]);
        assert_eq!(out[1..3], [A, A]);
        assert!((out[3][0] + 1.2).abs() < 1e-6);
        assert_eq!(plan.render(&frames[..2], mask, &|| false), Err(Error::Inputs));
        let mut wrong = frames;
        wrong[2].read = shot(2);
        assert_eq!(plan.render(&wrong, mask, &|| false), Err(Error::Inputs));
    }

    #[test]
    fn refuse_invalid_numbers_shapes_and_hidden_color() {
        assert!(WIPE.plan(GRID, 1, 2, f32::NAN).is_err());
        assert!(Wipe { softness: 0.0, ..WIPE }.validate().is_err());
        assert!(Restore { tolerance: FIX.threshold, ..FIX }.validate().is_err());
        assert!(Restore { strength: f32::INFINITY, ..FIX }.validate().is_err());
        for width in [0, usize::MAX, 16384] {
            assert!(matches!(FIX.plan(Grid { width, height: 2048, ..GRID }, 1, 0, 2), Err(Error::Extent)));
        }
        let plan = WIPE.plan(GRID, 1, 2, 0.0).unwrap();
        let read = plan.reads()[0];
        for pixel in [[f32::NAN, 0.0, 0.0, 1.0], [1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.1], [65505.0, 0.0, 0.0, 1.0]] {
            assert_eq!(plan.render(&[Frame { read, pixels: &[pixel] }], None, &|| false), Err(Error::PixelRange));
        }
        assert_eq!(plan.render(&[Frame { read, pixels: &[] }], None, &|| false), Err(Error::Inputs));
    }

    #[test]
    fn cancellation_discards_partial_and_completed_work() {
        let plan = FIX.plan(Grid { width: 1025, ..GRID }, 0, 0, 1).unwrap();
        let frames = [Frame { read: plan.reads()[0], pixels: &[A; 1025] }];
        for cancel_at in 1..=3 {
            let calls = Cell::new(0);
            assert_eq!(
                plan.render(&frames, None, &|| {
                    calls.set(calls.get() + 1);
                    calls.get() == cancel_at
                }),
                Err(Error::Cancelled)
            );
        }
    }
}
