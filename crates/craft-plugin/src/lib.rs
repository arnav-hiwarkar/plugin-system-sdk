//! Compile-time types for the fixed Glow recipe.
//!
//! The image represents a step in a recipe. Authors borrow it to describe operations
//! without accessing pixel buffers or implementing an editor callback.
//! This preview checks signatures only. It cannot evaluate the recipe or grant access.
//!
//! ```no_run
#![doc = include_str!("../tests/fixtures/dependent/src/lib.rs")]
//! ```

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
