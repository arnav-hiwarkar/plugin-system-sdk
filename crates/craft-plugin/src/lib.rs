//! Data-only authoring with the optional `recipes` feature, plus compile-time types for the fixed Glow recipe.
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

/// Recipe API 1.36. Author programs can construct a package offline. No author code runs in the editor.
///
/// ```
/// use craft_plugin::author::{Field, Node, Recipe, Settings};
/// # fn package() -> Result<Vec<u8>, String> {
/// let settings = Settings::Portrait { radius: 3, detail_gain: 1.0, tone_gain: 1.0 };
/// let mut recipe = Recipe::new("studio.example.cool", [1,0,0], settings)?;
/// recipe.field = Some(Field {
///     version: 1,
///     nodes: vec![Node::Source, Node::Constant([0.9, 0.95, 1.0]), Node::Mul(0,1)],
/// });
/// recipe.pack()
/// # }
/// ```
#[cfg(feature = "recipes")]
pub mod author {
    pub use craft_plugin_review::{
        Adapter, Block, ColorBinding, ColorControl, ColorModel, Combine, Condition, Control, ControlKind, ControlPoint, ControlStyle, ControlView,
        Cubic, Destination, Draft, Fragment, Gradient, GradientInput, Interpolation, MAX_CUBE_BYTES, MeshPlacement, ObjMesh, Op, Palette,
        PaletteFormat, PanelStop, PortraitBudget, Program, SampledCurve, SelectionFit, Settings, Slider, SpatialPath, Stop, Swatches, Template,
        TemplateInfo, Transition, Variation, VariationChoice, Wire, read_cube,
        recipe::{
            API, Appearance, BrushSpec, CameraFrame, ComputePlan, Drift, Field, FieldInfo, Formation, FrameSignals, Grade, Instance, Lut, Motion,
            Node, PackFile, RasterRow, Recipe, SCHEMA_ID, Simulation, Solid, Timeline, ToolDefaults, audio, optics,
        },
        reference::Reference,
    };
}
