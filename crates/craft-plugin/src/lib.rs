//! Compile-time types for the Glow recipe. The host evaluates the image operations.

mod recipe;

/// Names used by a Glow recipe.
pub mod prelude {
    pub use crate::recipe::{Extent::Halo, Image, Px, Result, white};
    pub use craft_plugin_derive::Inputs;
}

/// Check a Glow entry point and its input metadata without invoking the recipe.
#[macro_export]
macro_rules! plugin {
    (effect "glow" => $entry:ident;) => {
        const _: (&'static str, f32, f32, f32) = Glow::__STRENGTH;
        const _: fn($crate::prelude::Image, &Glow) -> $crate::prelude::Result<$crate::prelude::Image> = $entry;
    };
}
