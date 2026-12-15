use core::convert::Infallible;

/// A symbolic image in a recipe. Only the host supplies pixels.
pub struct Image(Infallible);

/// The return type of a recipe entry point.
pub type Result<T> = core::result::Result<T, Infallible>;

/// A distance in full-resolution pixels.
pub struct Px(pub f32);

/// A luminance threshold relative to reference white.
pub struct White(f32);

/// Express a threshold as a fraction of reference white.
pub fn white(value: f32) -> White {
    White(value)
}

/// The output bounds of a light operation.
pub enum Extent {
    /// Crop the spread to the source frame.
    Halo,
}

impl Image {
    /// Keep pixels at or above the luminance threshold.
    pub fn bright(&self, White(_threshold): White) -> Image {
        match self.0 {}
    }

    /// Blur with the given standard deviation.
    pub fn blur(&self, _sigma: Px) -> Image {
        match self.0 {}
    }

    /// Add a scaled spread to the source.
    pub fn light(&self, _spread: Image, _strength: f32, _extent: Extent) -> Image {
        match self.0 {}
    }
}
