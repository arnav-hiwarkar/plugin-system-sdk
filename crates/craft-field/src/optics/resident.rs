//! Separable bloom prepared for a host's linear floating-point compositor.
use super::{Glow, Pass, Primaries, Stack};

/// WGSL module for a 16×16 host with src, aux, out, out_dims and P uniforms.
/// u[0] holds radius, tent mode, a zero rounding mask and a reserved word.
/// f[0] contains luma coefficients and threshold, f[1] contains tint times gain and knee.
pub const BLOOM_WGSL: &str = include_str!("bloom.wgsl");

/// All settings are resolved before the host records any work.
pub struct BloomPass {
    pub radius: u32,
    pub tent: bool,
    pub luma_threshold: [f32; 4],
    pub light_knee: [f32; 4],
}

impl Stack {
    /// Only complete linear stacks enter this path. A declined plan needs the CPU renderer.
    pub fn bloom_passes(&self, size: [usize; 2], scale: f32, primaries: Primaries) -> Result<Option<Vec<BloomPass>>, &'static str> {
        self.validate()?;
        Self::admit(size[0], size[1])?;
        if !scale.is_finite() || scale <= 0. {
            return Err("Invalid optical scale.");
        }
        if self.strength != 1. || self.contrast != 1. || self.saturation != 1. {
            return Ok(None);
        }
        let [r, g, b] = primaries.coefficients();
        let mut work = 0usize;
        let mut plan = Vec::with_capacity(self.passes().len());
        for pass in self.passes() {
            let tent = match pass {
                Pass::Bloom { .. } => false,
                Pass::SoftGlow { .. } => true,
                _ => return Ok(None),
            };
            let Some(Glow { radius, threshold, knee, gain, tint }) = pass.glow() else { return Ok(None) };
            let radius = ((radius as f32 * scale).round() as u32).clamp(1, 96);
            work += 4 * radius as usize + 3;
            if work > (512 * 1024 * 1024) / (size[0] * size[1]) {
                return Ok(None);
            }
            let [red, green, blue] = tint.map(|v| v * gain);
            plan.push(BloomPass { radius, tent, luma_threshold: [r, g, b, threshold], light_knee: [red, green, blue, knee] });
        }
        Ok(Some(plan))
    }
}
