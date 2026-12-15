use crate::{ControlKind, ControlStyle, Draft, Op, Program, Settings, Wire, reference::Reference};
use serde::{Deserialize, Serialize};

type Rgb = [f32; 3];

/// Explicit examples in the host's RGB encoding. These stay with the author.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Swatches {
    pub include: Vec<[u8; 3]>,
    pub exclude: Vec<[u8; 3]>,
    pub clusters: u8,
}

/// A two-class nearest-centroid classifier trained independently per class.
/// Only numerical constants and ordinary bounded field instructions enter a package.
#[derive(Clone, Debug)]
pub struct ColorModel {
    include: Vec<Rgb>,
    exclude: Vec<Rgb>,
}

fn distance(a: Rgb, b: Rgb) -> f32 {
    a.into_iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum()
}

fn nearest(centers: &[Rgb], point: Rgb) -> (usize, f32) {
    centers.iter().enumerate().fold((0, f32::INFINITY), |best, (i, &center)| {
        let d = distance(center, point);
        if d < best.1 { (i, d) } else { best }
    })
}

fn train(samples: &[[u8; 3]], k: usize, current: &impl Fn() -> bool) -> Result<Vec<Rgb>, String> {
    let mut points: Vec<_> = samples.iter().map(|rgb| rgb.map(|c| f32::from(c) / 255.0)).collect();
    points.sort_unstable_by(|a, b| a[0].total_cmp(&b[0]).then_with(|| a[1].total_cmp(&b[1])).then_with(|| a[2].total_cmp(&b[2])));
    let mut centers = vec![*points.first().ok_or("Choose a color in both groups.")?];
    while centers.len() < k {
        let mut farthest = 0.0;
        let mut add = None;
        for &point in &points {
            let (_, d) = nearest(&centers, point);
            if d > farthest {
                farthest = d;
                add = Some(point);
            }
        }
        let Some(point) = add else {
            break;
        };
        centers.push(point);
    }
    for _ in 0..8 {
        if !current() {
            return Err("Color training cancelled.".into());
        }
        let mut sums = [[0.0; 3]; 4];
        let mut counts = [0u16; 4];
        for &point in &points {
            let (index, _) = nearest(&centers, point);
            counts[index] += 1;
            for (total, v) in sums[index].iter_mut().zip(point) {
                *total += v;
            }
        }
        let mut changed = false;
        for (i, center) in centers.iter_mut().enumerate() {
            if counts[i] == 0 {
                continue;
            }
            let mean = sums[i].map(|x| x / f32::from(counts[i]));
            changed |= *center != mean;
            *center = mean;
        }
        if !changed {
            break;
        }
    }
    Ok(centers)
}

impl Swatches {
    pub const MAX_BYTES: usize = 16 * 1024;
    pub const MAX_PER_CLASS: usize = 128;

    pub fn read(data: &[u8]) -> Result<Self, String> {
        if data.len() > Self::MAX_BYTES {
            return Err("Use a swatch file up to 16 KiB.".into());
        }
        serde_json::from_slice(data).map_err(|e| format!("Invalid swatches. {e}"))
    }

    /// Farthest-first initialization, at most eight Lloyd iterations and four centers per class.
    pub fn fit(&self, current: impl Fn() -> bool) -> Result<ColorModel, String> {
        if !current() {
            return Err("Color training cancelled.".into());
        }
        if !(1..=4).contains(&self.clusters) || ![&self.include, &self.exclude].iter().all(|s| (1..=Self::MAX_PER_CLASS).contains(&s.len())) {
            return Err("Choose 1–128 RGB swatches per group and 1–4 clusters.".into());
        }
        if self.include.iter().any(|p| self.exclude.contains(p)) {
            return Err("The same color cannot appear in both groups.".into());
        }
        let fit = |s: &[[u8; 3]]| train(s, usize::from(self.clusters), &current);
        let model = ColorModel { include: fit(&self.include)?, exclude: fit(&self.exclude)? };
        if !current() {
            return Err("Color training cancelled.".into());
        }
        if model.include.iter().any(|v| nearest(&model.exclude, *v).1 < 1e-10) {
            return Err("The groups have overlapping centers. Change the samples or increase the cluster count.".into());
        }
        Ok(model)
    }
}

impl ColorModel {
    /// Signed Euclidean distance margin. Positive values favor the included colors.
    pub fn margin(&self, rgb: [u8; 3]) -> f32 {
        let point = rgb.map(|v| f32::from(v) / 255.0);
        nearest(&self.exclude, point).1.sqrt() - nearest(&self.include, point).1.sqrt()
    }

    /// Compose the learned decision surface with other host math. This adds at most 23 nodes.
    pub fn decision<'id>(&self, p: &mut Program<'id>, input: Wire<'id>) -> Result<Wire<'id>, String> {
        let mut group = |centers: &[Rgb]| -> Result<Wire<'id>, String> {
            let mut best = None;
            for &center in centers {
                let vector = p.vector(center)?;
                let d = p.apply(Op::Distance, [input, vector])?;
                best = Some(if let Some(previous) = best { p.apply(Op::Min, [previous, d])? } else { d });
            }
            best.ok_or_else(|| "Missing color group.".to_string())
        };
        let yes = group(&self.include)?;
        let no = group(&self.exclude)?;
        p.apply(Op::Sub, [no, yes])
    }

    /// Build an editable selective tint or a grayscale confidence view.
    pub fn draft(&self, id: &str, operation: Reference) -> Result<Draft, String> {
        let settings = match operation {
            Reference::Portrait => Settings::Portrait { radius: 1, detail_gain: 1.0, tone_gain: 1.0 },
            Reference::Grade => Settings::Grade { contrast: 1.0, saturation: 1.0, strength: 1.0 },
            _ => return Err("Use Grade or Portrait for a color key.".into()),
        };
        let draft = Draft::build_program(id, [1, 0, 0], settings, |p| {
            let input = p.apply(Op::Source, [])?;
            let score = self.decision(p, input)?;
            let bias = p.slider("Threshold", 0.0, -1.0..=1.0)?;
            let width = p.slider("Softness", 0.08, 0.001..=0.75)?;
            let lo = p.apply(Op::Sub, [bias, width])?;
            let hi = p.apply(Op::Add, [bias, width])?;
            let confidence = p.apply(Op::Smooth, [lo, hi, score])?;
            let strength = p.slider("Tint amount", 0.65, 0.0..=1.0)?;
            let amount = p.apply(Op::Mul, [strength, confidence])?;
            let tint = p.color("Tint", [0.05, 0.62, 0.85])?;
            let result = p.apply(Op::Mix, [input, tint, amount])?;
            let inspect = p.control("Show mask", ControlKind::Toggle, 0.0, 0.0..=1.0)?;
            p.apply(Op::Mix, [result, confidence, inspect])
        })?;
        draft
            .with_style(
                "Threshold",
                ControlStyle {
                    section: "Color key".into(),
                    hint: "Raise to keep only colors closer to the included group.".into(),
                    ..Default::default()
                },
            )?
            .with_style("Softness", ControlStyle { logarithmic: true, ..Default::default() })?
            .with_style("Tint amount", ControlStyle { section: "Finish".into(), ..Default::default() })
    }
}
