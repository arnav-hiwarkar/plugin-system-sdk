use super::{Pass, Stack, scaled_distance};

/// Nonempty half-open rectangle in the full render grid, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    pub min: [usize; 2],
    pub end: [usize; 2],
}

impl Region {
    /// Reject empty rectangles and unrepresentable exclusive endpoints.
    pub fn new([x, y]: [usize; 2], [w, h]: [usize; 2]) -> Option<Self> {
        if w == 0 || h == 0 {
            return None;
        }
        Some(Self { min: [x, y], end: [x.checked_add(w)?, y.checked_add(h)?] })
    }

    fn expand(self, frame: Self, before: [usize; 2], after: [usize; 2]) -> Self {
        Self {
            min: std::array::from_fn(|i| self.min[i].saturating_sub(before[i])),
            end: std::array::from_fn(|i| self.end[i].saturating_add(after[i]).min(frame.end[i])),
        }
    }
}

/// Zero-based index in the bound stack that forced a conservative full frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FullFrameReason {
    RecursiveDiffusion(usize),
    LensDisplacement(usize),
}

/// Geometric support and conservative bounds including CPU accumulation history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RegionPlan {
    pub bounds: Region,
    pub with_history: Region,
    pub fallback: Option<FullFrameReason>,
}

#[derive(Clone, Copy)]
enum Direction {
    Input,
    Output,
}

impl Stack {
    /// Walk backwards from requested output pixels. Use with_history for CPU dependencies.
    /// The renderer still requires a complete admitted frame.
    pub fn required_input(&self, size: [usize; 2], scale: f32, output: Region) -> Result<RegionPlan, &'static str> {
        self.regions(size, scale, output, Direction::Input)
    }

    /// Walk forwards from changed input pixels to the affected extent on the same canvas.
    pub fn affected_output(&self, size: [usize; 2], scale: f32, input: Region) -> Result<RegionPlan, &'static str> {
        self.regions(size, scale, input, Direction::Output)
    }

    fn regions(&self, size: [usize; 2], scale: f32, region: Region, direction: Direction) -> Result<RegionPlan, &'static str> {
        self.validate()?;
        Self::admit(size[0], size[1])?;
        if !scale.is_finite() || scale <= 0.0 {
            return Err("Invalid optical scale.");
        }
        let frame = Region { min: [0; 2], end: size };
        let mut bounds = region.expand(frame, [0; 2], [0; 2]);
        if (0..2).any(|i| bounds.min[i] >= bounds.end[i]) {
            return Err("The optical region must intersect the frame.");
        }
        let mut with_history = bounds;
        if self.strength() != 0. {
            let mut passes = self.passes().iter().enumerate();
            while let Some((index, &pass)) = match direction {
                Direction::Input => passes.next_back(),
                Direction::Output => passes.next(),
            } {
                if pass.glow().is_some_and(|g| g.tint.map(|t| t * g.gain) == [0.; 3]) {
                    continue;
                }
                let full = |reason| Ok(RegionPlan { bounds: frame, with_history: frame, fallback: Some(reason) });
                let (lo, hi) = match pass {
                    Pass::Grain { .. } | Pass::Raster { .. } => continue,
                    Pass::Lens { bend, fringe, .. } => {
                        if (bend * 2048.).round() == 0. && (fringe * 128.).round() == 0. {
                            continue;
                        }
                        return full(FullFrameReason::LensDisplacement(index));
                    }
                    Pass::Diffusion { .. } => return full(FullFrameReason::RecursiveDiffusion(index)),
                    Pass::Crt { split, .. } => {
                        let pad = [scaled_distance(split, scale, 0, 32), 0];
                        (pad, pad)
                    }
                    Pass::Kernel { weights, amount, .. } => {
                        if amount == 0. {
                            continue;
                        }
                        let mut lo = [0; 2];
                        let mut hi = [0; 2];
                        for (tap, weight) in weights.into_iter().enumerate() {
                            if weight != 0. {
                                for (axis, position) in [tap % 3, tap / 3].into_iter().enumerate() {
                                    if position == 0 {
                                        lo[axis] = 1;
                                    }
                                    if position == 2 {
                                        hi[axis] = 1;
                                    }
                                }
                            }
                        }
                        (lo, hi)
                    }
                    Pass::Outline { gain, tint, .. } if tint.map(|t| t * gain) == [0.; 3] => continue,
                    Pass::Outline { .. } | Pass::Contour { .. } => ([1; 2], [1; 2]),
                    Pass::Bloom { radius, .. } | Pass::SoftGlow { radius, .. } | Pass::Aperture { radius, .. } => {
                        let pad = [scaled_distance(radius, scale, 1, 96); 2];
                        let axes = if matches!(pass, Pass::Aperture { .. }) { 1 } else { 2 };
                        match direction {
                            Direction::Input => with_history.min[..axes].fill(0),
                            Direction::Output => with_history.end[..axes].copy_from_slice(&size[..axes]),
                        }
                        (pad, pad)
                    }
                };
                let (before, after) = match direction {
                    Direction::Input => (lo, hi),
                    Direction::Output => (hi, lo),
                };
                bounds = bounds.expand(frame, before, after);
                with_history = with_history.expand(frame, before, after);
            }
        }
        Ok(RegionPlan { bounds, with_history, fallback: None })
    }
}

#[cfg(test)]
mod tests;
