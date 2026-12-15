//! Validated pinhole snapshots. No scene handles, projection callbacks or implicit camera reads.
use crate::{Vector, dot, formation::Instance};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraFrame {
    pub eye: Vector,
    pub right: Vector,
    pub down: Vector,
    pub forward: Vector,
    pub focal_px: f32,
    pub viewport: [u32; 2],
}

impl CameraFrame {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.viewport.iter().any(|n| !(1..=65536).contains(n))
            || !(0.01..=1.0e8).contains(&self.focal_px)
            || !self.eye.iter().all(|v| v.is_finite() && v.abs() <= 1.0e9)
        {
            return Err("Supply a finite camera, a positive focal length and a bounded viewport.");
        }
        let basis = [self.right, self.down, self.forward];
        for (i, &axis) in basis.iter().enumerate() {
            if !(0.999..=1.001).contains(&dot(axis, axis)) || !basis[..i].iter().all(|v| dot(*v, axis).abs() <= 0.001) {
                return Err("Supply three perpendicular, normalized camera axes.");
            }
        }
        Ok(())
    }

    /// Pixel coordinates relative to the top left and signed-axis depth in world units.
    pub fn project(&self, world: Vector) -> Result<Vector, &'static str> {
        self.validate()?;
        let delta = std::array::from_fn(|i| world[i] - self.eye[i]);
        let depth = dot(delta, self.forward);
        if !(0.0001..=1.0e9).contains(&depth) {
            return Err("The point is behind or outside the camera depth range.");
        }
        let scale = self.focal_px / depth;
        let [w, h] = self.viewport;
        let point = [w as f32 * 0.5 + dot(delta, self.right) * scale, h as f32 * 0.5 + dot(delta, self.down) * scale, depth];
        if !point.iter().all(|v| v.is_finite()) {
            return Err("Camera projection overflowed.");
        }
        Ok(point)
    }

    /// Place a pixel center on a plane perpendicular to the viewing direction.
    pub fn unproject(&self, [x, y, depth]: Vector) -> Result<Vector, &'static str> {
        self.validate()?;
        if !(0.0001..=1.0e9).contains(&depth) {
            return Err("Choose a positive camera depth.");
        }
        let [w, h] = self.viewport;
        self.world((x - w as f32 * 0.5) * depth / self.focal_px, (y - h as f32 * 0.5) * depth / self.focal_px, depth)
    }

    fn world(&self, x: f32, y: f32, z: f32) -> Result<Vector, &'static str> {
        let point: Vector = std::array::from_fn(|i| self.eye[i] + x * self.right[i] + y * self.down[i] + z * self.forward[i]);
        if !point.iter().all(|v| v.is_finite() && v.abs() <= 1.0e9) {
            return Err("Camera placement exceeds world bounds.");
        }
        Ok(point)
    }

    /// A rigid camera-relative volume. One layout unit spans the shorter viewport edge at distance.
    /// Positive z moves away. Preserve local Euler angles for the native adapter.
    pub fn place(&self, mut instance: Instance, distance: f32) -> Result<Instance, &'static str> {
        self.validate()?;
        if !(0.0001..=1.0e9).contains(&distance)
            || !instance.angles.iter().all(|v| v.is_finite())
            || !instance.color.iter().all(|v| (0.0..=1.0).contains(v))
        {
            return Err("Check camera distance, object angles and color.");
        }
        let span = self.viewport[0].min(self.viewport[1]) as f32 * distance / self.focal_px;
        let [x, y, z] = instance.center.map(|n| n * span);
        instance.size *= span;
        let depth = distance + z;
        if !(0.0001..=1.0e9).contains(&depth) || !(0.000001..=1.0e9).contains(&instance.size) {
            return Err("Keep every object in front of the camera and within size limits. Reduce layout depth.");
        }
        instance.center = self.world(x, y, depth)?;
        Ok(instance)
    }
}
