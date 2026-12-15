use super::{Appearance, Context, Field, Kernel, Node, Vector};

/// A bounded series of synchronized vector samples. Reuse the same registers across instants.
pub struct Timeline<'a> {
    kernel: Kernel<'a>,
    outputs: bool,
}

impl Field {
    /// Source varies per object. Time supplies a second independent coordinate, constant across the row.
    pub fn timeline(&self, objects: usize, samples: usize) -> Result<Timeline<'_>, &'static str> {
        if self.uses_raster() || self.uses_meter() || self.nodes.contains(&Node::Position) {
            return Err("A timeline accepts object values and normalized time only.");
        }
        Ok(Timeline { kernel: self.kernel(objects, samples)?, outputs: self.has_outputs() })
    }
}

impl Timeline<'_> {
    /// The caller supplies one normalized input per object and receives its path in place.
    pub fn sample(&mut self, frame: usize, time: f32, values: &mut [Vector], styles: Option<&mut [Appearance]>) -> Result<(), &'static str> {
        if !(0.0..=1.0).contains(&time) || self.outputs != styles.is_some() || styles.as_ref().is_some_and(|v| v.len() != values.len()) {
            return Err("Use normalized time and match the number of objects and outputs.");
        }
        self.kernel.evaluate(frame, values, styles, Context::Time(time))
    }
}
