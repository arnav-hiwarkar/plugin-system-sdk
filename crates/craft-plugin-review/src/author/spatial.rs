use crate::{
    Draft, Op, Settings,
    recipe::{Formation, Simulation},
};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    schema: String,
    formation: Formation,
    closed: bool,
    points: Vec<[f32; 3]>,
    simulation: Option<Simulation>,
}

/// A polyline measured in the composition's shorter-side units. Each leg stores
/// its destination and cumulative fraction of the total length.
#[derive(Clone, Debug)]
pub struct SpatialPath {
    formation: Formation,
    closed: bool,
    first: [f32; 3],
    legs: Vec<([f32; 3], f32)>,
    simulation: Option<Simulation>,
}

impl SpatialPath {
    /// Maximum size of a craft.spatial.1 description.
    pub const MAX_BYTES: usize = 8192;
    /// Six blocks per leg plus seven for the initial point and loop controls.
    pub const MAX_SEGMENTS: usize = 9;
    /// Keep inverse lengths within the field's constant range.
    pub const MIN_FRACTION: f32 = 1.0 / 65536.0;

    /// Parse an offline path, including optional native sphere physics.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > Self::MAX_BYTES {
            return Err(format!("Keep the spatial description within {} bytes.", Self::MAX_BYTES));
        }
        let input: Input = serde_json::from_slice(bytes).map_err(|e| format!("Invalid spatial description. {e}"))?;
        if input.schema != "craft.spatial.1" {
            return Err("Choose a craft.spatial.1 description.".into());
        }
        Self::new(input.formation, &input.points, input.closed, input.simulation)
    }

    /// Supply normalized XYZ vertices in traversal order. For a loop the last
    /// leg back to the first point is implicit and counts toward the budget.
    pub fn new(formation: Formation, points: &[[f32; 3]], closed: bool, simulation: Option<Simulation>) -> Result<Self, String> {
        formation.admit_motion(simulation.is_some())?;
        if let Some(sim) = simulation {
            sim.validate()?;
            if sim.layer_radius.is_some() {
                return Err("Choose sphere simulation v1 for a spatial path.".into());
            }
        }
        let min = if closed { 3 } else { 2 };
        let max = Self::MAX_SEGMENTS + usize::from(!closed);
        if !(min..=max).contains(&points.len()) || formation.count < min as u8 {
            return Err(format!("Use {min} to {max} vertices and at least {min} solids. Leave the closing edge implicit."));
        }
        if points.iter().flatten().any(|v| !(0.0..=1.0).contains(v)) {
            return Err("Use finite XYZ coordinates from zero to one.".into());
        }
        let first = points[0];
        let mut previous = first;
        let mut legs = Vec::with_capacity(Self::MAX_SEGMENTS);
        let mut total = 0.0;
        let scale = [formation.spread, formation.spread, formation.depth].map(f64::from);
        for point in points.iter().copied().skip(1).chain(closed.then_some(first)) {
            let length = (0..3).map(|i| ((f64::from(point[i]) - f64::from(previous[i])) * scale[i]).powi(2)).sum::<f64>().sqrt();
            total += length;
            legs.push((point, total));
            previous = point;
        }
        let mut start = 0.0;
        let legs = legs
            .into_iter()
            .map(|(point, distance)| {
                let end = (distance / total) as f32;
                let fraction = end - start;
                if !(Self::MIN_FRACTION..=1.0).contains(&fraction) {
                    return Err(
                        "Separate adjacent vertices after applying spread and depth. Each leg must span at least 1/65536 of the path.".to_owned()
                    );
                }
                start = end;
                Ok((point, end))
            })
            .collect::<Result<_, _>>()?;
        Ok(Self { formation, closed, first, legs, simulation })
    }

    /// Build an editable Formation and preflight the default pose or simulated
    /// track. Return false from current to cancel without publishing a draft.
    pub fn draft(&self, id: &str, current: impl Fn() -> bool) -> Result<Draft, String> {
        let check = || if current() { Ok(()) } else { Err("Spatial authoring cancelled.") };
        check()?;
        let mut draft = Draft::build_program(id, [1, 0, 0], Settings::Formation(self.formation), |p| {
            let order = p.apply(Op::Source, [])?;
            let at = if self.closed {
                let count = f32::from(self.formation.count);
                let span = p.scalar((count - 1.0) / count)?;
                let offset = p.apply(Op::Mul, [order, span])?;
                let phase = p.slider("Loop phase", 0.0, 0.0..=1.0)?;
                let shifted = p.apply(Op::Add, [offset, phase])?;
                p.apply(Op::Fract, [shifted])?
            } else {
                let extent = p.slider("Path extent", 1.0, 0.0..=1.0)?;
                p.apply(Op::Mul, [order, extent])?
            };
            let mut position = p.vector(self.first)?;
            let mut start = 0.0;
            for &(point, finish) in &self.legs {
                check()?;
                let origin = p.scalar(start)?;
                let delta = p.apply(Op::Sub, [at, origin])?;
                let scale = p.scalar((finish - start).recip())?;
                let weight = p.apply(Op::Mul, [delta, scale])?;
                let end = p.vector(point)?;
                position = p.apply(Op::Mix, [position, end, weight])?;
                start = finish;
            }
            Ok(position)
        })?;
        draft.simulation = self.simulation;
        let recipe = draft.recipe()?;
        let field = recipe.field.as_ref();
        if let Some(sim) = self.simulation {
            sim.poses(&self.formation, field, || !current())?;
        } else {
            self.formation.instances(field)?;
        }
        check()?;
        Ok(draft)
    }
}
