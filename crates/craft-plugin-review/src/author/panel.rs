//! Turn bound pass values into an editable program using ordinary controls.
//! Editors need no new interpreter, UI extension or permission.
use super::{Draft, Settings, blocks::Op, program::Program};
use crate::{ControlKind, ControlStyle, Variation};
use craft_field::optics::Pass;

struct Axis {
    label: &'static str,
    default: f32,
    min: f32,
    max: f32,
    pixels: bool,
}

fn slider(label: &'static str, value: &mut f32, max: f32) -> Axis {
    let default = std::mem::replace(value, max);
    Axis { label, default, min: 0., max, pixels: false }
}

fn pixels(label: &'static str, value: &mut u8, min: u8, max: u8) -> Axis {
    let default = std::mem::replace(value, max);
    Axis { label, default: default.into(), min: min.into(), max: max.into(), pixels: true }
}

// Binding multiplies each lane by the authored ceiling. Choose powers of
// two for real-valued lanes and use the renderer's rounding for pixels.
fn controls(pass: &mut Pass) -> (&'static str, [Axis; 3]) {
    match pass {
        Pass::Lens { bend, fringe, shade } => ("Lens", [slider("Bend", bend, 1.), slider("Fringe", fringe, 1.), slider("Vignette", shade, 1.)]),
        Pass::Grain { amount, chroma, cell, .. } => {
            ("Grain", [slider("Amount", amount, 0.5), slider("Color", chroma, 1.), pixels("Cell", cell, 1, 32)])
        }
        Pass::Crt { scan, grille, split, .. } => ("CRT", [slider("Scan", scan, 1.), slider("Grille", grille, 1.), pixels("Split", split, 0, 32)]),
        Pass::Raster { depth, phase, gain, .. } => {
            ("Line screen", [slider("Depth", depth, 1.), slider("Phase", phase, 1.), slider("Gain", gain, 2.)])
        }
        Pass::Kernel { amount, gain, bias, .. } => {
            let sign = if *bias < 0. { -1. } else { 1. };
            *bias *= sign;
            let offset = slider(if sign < 0. { "Darken" } else { "Lift" }, bias, 2.);
            *bias *= sign;
            ("Kernel", [slider("Amount", amount, 1.), slider("Gain", gain, 2.), offset])
        }
        Pass::Contour { gain, threshold, softness, .. } => {
            ("Contour", [slider("Gain", gain, 8.), slider("Threshold", threshold, 16.), Axis { min: 0.001, ..slider("Softness", softness, 4.) }])
        }
        Pass::Outline { gain, threshold, softness, .. } => {
            ("Outline", [slider("Gain", gain, 8.), slider("Threshold", threshold, 16.), Axis { min: 0.001, ..slider("Softness", softness, 4.) }])
        }
        Pass::Aperture { gain, threshold, radius, .. } => light("Aperture", gain, threshold, radius),
        Pass::Bloom { gain, threshold, radius, .. } => light("Bloom", gain, threshold, radius),
        Pass::SoftGlow { gain, threshold, radius, .. } => light("Soft glow", gain, threshold, radius),
        Pass::Diffusion { gain, threshold, radius, .. } => light("Diffusion", gain, threshold, radius),
    }
}

fn light(title: &'static str, gain: &mut f32, threshold: &mut f32, radius: &mut u8) -> (&'static str, [Axis; 3]) {
    (title, [slider("Gain", gain, 8.), slider("Threshold", threshold, 16.), pixels("Radius", radius, 1, 96)])
}

fn effective(draft: &Draft) -> Result<Vec<Pass>, String> {
    let recipe = draft.recipe()?;
    let (Some(plan), Settings::Grade { contrast, saturation, strength }) = (&recipe.optics, recipe.settings) else {
        return Err("Choose a spatial Grade with one or more optical passes.".into());
    };
    Ok(plan.bind(recipe.field.as_ref(), contrast, saturation, strength)?.passes().to_vec())
}

impl Draft {
    /// Replace an optical program with independent pass controls. Preserve
    /// the exact bound stack for the current defaults and every named look.
    /// The original draft is untouched on refusal.
    pub fn with_optical_panel(&self) -> Result<Self, String> {
        self.panel_from(None)
    }

    /// Bind each source at its own pass indices, then compile a single panel.
    /// The base grade frames the entire stack. No second global grade is implied.
    pub fn append_optics(&self, other: &Draft) -> Result<Self, String> {
        if !matches!(other.settings, Settings::Grade { contrast: 1., saturation: 1., strength: 1. }) {
            return Err(
                "Choose an optical Grade with neutral Contrast, Saturation and Strength. The combined stack uses the first grade’s global settings."
                    .into(),
            );
        }
        self.panel_from(Some(other))
    }

    fn panel_from(&self, other: Option<&Draft>) -> Result<Self, String> {
        let sources = std::iter::once(self).chain(other);
        let mut version = 1;
        let mut names = Vec::<&str>::new();
        for draft in sources.clone() {
            let stack = draft.optics.as_ref().ok_or("Choose a Grade with one or more optical passes.")?;
            version = version.max(stack.version);
            draft.recipe()?;
            for look in &draft.variations {
                if !names.iter().any(|v| v.eq_ignore_ascii_case(&look.name)) {
                    names.push(&look.name);
                }
            }
        }
        if names.len() > Variation::LIMIT {
            return Err("Use at most twelve distinct variation names across both stacks.".into());
        }
        let combined = |name: Option<&str>| -> Result<Vec<Pass>, String> {
            let mut passes = Vec::new();
            for source in sources.clone() {
                let look = name.and_then(|n| source.variations.iter().find(|v| v.name.eq_ignore_ascii_case(n)));
                let values = match look {
                    Some(v) => effective(&source.use_variation(&v.name)?)?,
                    None => effective(source)?,
                };
                passes.extend(values);
            }
            if passes.len() > 4 {
                return Err(format!("This combination has {} passes. Remove passes until at most four remain.", passes.len()));
            }
            Ok(passes)
        };
        let mut panel = self.panel_defaults(combined(None)?, version)?;
        for name in names {
            let bound = combined(Some(name))?;
            let variant = self.panel_defaults(bound.clone(), version)?;
            panel.variations.push(Variation::capture(name, &variant.recipe()?)?);
            if effective(&panel.use_variation(name)?)? != bound {
                return Err(format!("Independent controls would change {name}. Keep the existing program."));
            }
        }
        panel.source()?;
        Ok(panel)
    }

    fn panel_defaults(&self, bound: Vec<Pass>, version: u8) -> Result<Self, String> {
        let mut base = self.clone();
        base.variations.clear();
        base.layout.clear();
        let stack = base.optics.as_mut().ok_or("Choose an optical stack.")?;
        stack.version = version;
        stack.passes.clone_from(&bound);
        let mut layout = std::collections::BTreeMap::new();
        let blocks = Program::build(|p| {
            let n = stack.passes.len();
            let source = p.apply(Op::Source, [])?;
            let one = p.scalar(1.)?;
            let mut output = None;
            for (i, pass) in stack.passes.iter_mut().enumerate() {
                let (name, axes) = controls(pass);
                let mut channels = [one; 3];
                let mut scale = [1.; 3];
                for (j, axis) in axes.into_iter().enumerate() {
                    let label = format!("{} {}", i + 1, axis.label);
                    let kind = if axis.pixels { ControlKind::Integer } else { ControlKind::Continuous };
                    channels[j] = p.control(&label, kind, axis.default, axis.min..=axis.max)?;
                    scale[j] = 1. / axis.max;
                    layout.insert(
                        label,
                        ControlStyle {
                            section: format!("{} {name}", i + 1),
                            unit: if axis.pixels { "px".into() } else { String::new() },
                            ..Default::default()
                        },
                    );
                }
                let triplet = p.apply(Op::Join, channels)?;
                let factor = p.vector(scale)?;
                let value = p.apply(Op::Mul, [triplet, factor])?;
                output = Some(if let Some(previous) = output {
                    // The pass index is sampled between selector edges. Exact
                    // one-hot weights avoid cancellation in a+(b-a)*1.
                    let edge = p.scalar((i as f32 - 0.5) / (n - 1) as f32)?;
                    let take = p.apply(Op::Step, [edge, source])?;
                    let keep = p.apply(Op::Sub, [one, take])?;
                    let left = p.apply(Op::Mul, [previous, keep])?;
                    let right = p.apply(Op::Mul, [value, take])?;
                    p.apply(Op::Add, [left, right])?
                } else {
                    value
                });
            }
            output.ok_or_else(|| "Add an optical pass first.".to_owned())
        })?;
        let mut next = base.with_blocks(&blocks)?;
        next.layout = layout;
        if effective(&next)? != bound {
            return Err("These optical values cannot round-trip exactly through pass controls. Keep the original program.".into());
        }
        Ok(next)
    }
}
