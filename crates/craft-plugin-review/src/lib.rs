#![forbid(unsafe_code)]

#[cfg(feature = "author")]
mod author;
#[cfg(feature = "author")]
pub use author::{
    Draft,
    blocks::{Block, Op},
    combine::Combine,
    cube::{MAX_CUBE_BYTES, read_cube},
    curve::Cubic,
    fragment::{Fragment, subgraph::Subgraph},
    gradient::{Gradient, GradientInput, Interpolation, Stop},
    learn::{ColorModel, Swatches},
    mesh::{MeshPlacement, ObjMesh},
    portable::{Palette, PaletteFormat},
    program::{Program, Wire},
    sampled::SampledCurve,
    spatial::SpatialPath,
    templates::{Template, TemplateInfo},
    transition::Transition,
};
mod adapter;
#[cfg(feature = "author")]
pub mod compose;
pub use adapter::Adapter;
pub use adapter::Destination;
pub mod art;
mod canvas;
pub mod card;
mod color_panel;
pub mod contract;
pub mod delivery;
pub mod develop;
pub mod finish;
pub mod input;
pub mod inspection;
pub mod notes;
pub mod output;
pub mod picture;
pub mod preferences;
pub mod suite;
pub mod tool;
pub mod track_data;
pub mod update;
pub use craft_brush_pack as brush;
pub use craft_field as field;
mod carrier;
mod controls;
pub use craft_field::easing;
mod easing_panel;
pub mod library;
pub mod local_copy;
pub mod panel;
mod variation;
pub use controls::{ColorBinding, ColorControl, Condition, Control, ControlKind, ControlPoint, ControlStyle, ControlView, PanelStop, Slider};
pub use variation::{Variation, VariationChoice};
mod budget;
pub mod events;
pub mod health;
mod invocation;
mod preview;
pub use budget::{PortraitBudget, SelectionFit};
pub use invocation::{BoundProgram, Cancellation, Capabilities, Grant, Offer, PortraitResources, Settings};
pub use preview::PreviewTask;
use std::{fs, io::Read, path::Path, sync::Arc};
pub mod geometry;
pub mod glow;
pub mod recipe;
pub mod recovery;
pub mod reference;

use craft_ext_core::glow::GlowValidationError;
use glow::{Package, ReceiptComparison};
use reference::Reference;
use serde::Serialize;
use sha2::{Digest, Sha256};

pub const SDK_PIN: &str = "963e59c9cb9e372cb74e9b81fb441e9a686d5294";

/// Display data only. Neither a receipt nor a serialized status authorizes execution.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Status {
    pub id: String,
    pub version: [u32; 3],
    pub digest: String,
    pub schema: &'static str,
    pub finishes: Vec<&'static str>,
    pub comparison: Option<ReceiptComparison>,
    pub enabled: bool,
}

#[derive(Debug)]
struct Import {
    identity: Arc<invocation::Signals>,
    package: ReviewedPackage,
    source: Option<(std::path::PathBuf, String)>,
    comparison: Option<ReceiptComparison>,
}

// A worker may transiently hold the last strong reference while attaching a flag.
// Retiring an import must not depend on when that reference is released.
impl Drop for Import {
    fn drop(&mut self) {
        self.identity.revoke();
    }
}

#[derive(Debug)]
enum ReviewedPackage {
    Glow(Package),
    Tool { tool: Box<tool::Tool>, digest: String },
    Card { card: Box<card::Card>, digest: String },
    Recipe { recipe: Box<recipe::Recipe>, digest: String },
    Reference { operation: Reference, digest: String },
}

#[derive(Debug, Default)]
pub struct Review(Option<Import>, bool, events::Publisher);

mod safe_mode;

impl Drop for Review {
    fn drop(&mut self) {
        self.clear();
    }
}

impl Review {
    pub fn has_package(&self) -> bool {
        self.0.is_some()
    }

    /// Every attempt retires the previous import and its comparison, even when the new file is invalid.
    pub fn import(&mut self, bytes: &[u8]) -> Result<Status, String> {
        self.clear();
        let package = ReviewedPackage::read(bytes).inspect_err(|_| self.2.record(events::Kind::ImportRefused))?;
        let import = self.0.insert(Import { identity: Arc::new(invocation::Signals::default()), package, source: None, comparison: None });
        self.2.record(events::Kind::Imported);
        Ok(import.status())
    }

    /// Read one file chosen in the native picker. Automation must supply bytes through its own permitted reader.
    pub fn import_file(&mut self, path: &Path) -> Result<Status, String> {
        self.clear();
        let bytes = read_package(path).inspect_err(|_| self.2.record(events::Kind::ImportRefused))?;
        self.import_from(path, &bytes, None)
    }

    fn import_from(&mut self, path: &Path, bytes: &[u8], outer: Option<&str>) -> Result<Status, String> {
        let status = self.import(bytes)?;
        if let Some(import) = &mut self.0 {
            import.source = Some((path.to_owned(), outer.unwrap_or(&status.digest).to_owned()));
        }
        Ok(status)
    }

    /// Replace the previous comparison, including on blank or malformed input.
    pub fn compare(&mut self, line: &str) -> Result<Status, String> {
        let import = self.0.as_mut().ok_or("Import a package for review first.")?;
        import.identity.ensure_live()?;
        self.2.record(events::Kind::ReceiptChanged);
        import.identity.revoke();
        import.identity = Arc::new(invocation::Signals::default());
        import.comparison = Some(import.package.compare_test_line(line));
        Ok(import.status())
    }

    /// Identify the requested native capability for inspection. No invocation is authorized.
    pub fn operation(&self) -> Option<Reference> {
        self.0.as_ref()?.package.settings().map(Settings::operation)
    }

    pub fn status(&self) -> Option<Status> {
        self.0.as_ref().map(Import::status)
    }

    pub fn clear(&mut self) {
        if self.0.take().is_some() {
            self.2.record(events::Kind::Retired);
        }
    }
}

fn read_package(path: &Path) -> Result<Vec<u8>, String> {
    let info = fs::symlink_metadata(path).map_err(|e| format!("Cannot open package. {e}"))?;
    if !info.is_file() || info.len() > glow::MAX_PACKAGE_BYTES as u64 {
        return Err(format!("Choose a regular .craftplugin file up to {} bytes.", glow::MAX_PACKAGE_BYTES));
    }
    let file = fs::File::open(path).map_err(|e| format!("Cannot open package. {e}"))?;
    let mut bytes = Vec::with_capacity(info.len() as usize);
    file.take(info.len() + 1).read_to_end(&mut bytes).map_err(|e| format!("Cannot read package. {e}"))?;
    if bytes.len() as u64 != info.len() {
        return Err("The file changed. Choose the package again.".into());
    }
    Ok(bytes)
}

impl Import {
    fn status(&self) -> Status {
        let (id, version, finishes) = match &self.package {
            ReviewedPackage::Tool { tool, .. } => (tool.id.as_str(), tool.version, Vec::new()),
            ReviewedPackage::Card { card, .. } => (card.id.as_str(), card.version, Vec::new()),
            ReviewedPackage::Recipe { recipe, .. } => (recipe.id.as_str(), recipe.version, Vec::new()),
            ReviewedPackage::Glow(package) => (package.id(), package.version(), package.finishes().to_vec()),
            ReviewedPackage::Reference { operation, .. } => (operation.id(), reference::VERSION, Vec::new()),
        };
        let (digest, schema) = self.package.receipt_identity();
        Status { id: id.into(), version, digest: digest.into(), schema, finishes, comparison: self.comparison, enabled: false }
    }
}

impl ReviewedPackage {
    fn read(bytes: &[u8]) -> Result<Self, String> {
        let data = carrier::read(bytes, glow::MAX_DECLARATION).ok_or_else(|| GlowValidationError::Framing.to_string())?;
        if data.starts_with(br#"{"schema":"craft.suite."#) {
            return Err("Choose the containing folder in the plugin library and review one suite entry at a time. Suites cannot be nested.".into());
        }
        if data.starts_with(br#"{"schema":"craft.tool."#) {
            let tool = tool::Tool::read(data)?;
            if serde_json::to_vec(&tool).map_err(|e| e.to_string())? != data {
                return Err("Repack this tool to produce canonical bytes.".into());
            }
            return Ok(Self::Tool { tool: Box::new(tool), digest: package_digest(bytes) });
        }
        if data.starts_with(br#"{"schema":"craft.card."#) {
            let card = card::Card::read(data)?;
            if serde_json::to_vec(&card).map_err(|e| e.to_string())? != data {
                return Err("Repack this card to produce canonical bytes.".into());
            }
            return Ok(Self::Card { card: Box::new(card), digest: package_digest(bytes) });
        }
        if data.starts_with(br#"{"schema":"craft.recipe."#) {
            return Ok(Self::Recipe { recipe: Box::new(recipe::Recipe::read_member(data)?), digest: package_digest(bytes) });
        }
        if data.starts_with(b"{") {
            let operation = Reference::read_member(data).map_err(|e| e.to_string())?;
            return Ok(Self::Reference { operation, digest: package_digest(bytes) });
        }
        Package::read_member(bytes, data, SDK_PIN).map(Self::Glow).map_err(|e| e.to_string())
    }

    fn settings(&self) -> Option<Settings> {
        match self {
            Self::Reference { operation, .. } => Some(operation.defaults()),
            Self::Recipe { recipe, .. } => Some(recipe.settings),
            Self::Tool { .. } | Self::Glow(_) | Self::Card { .. } => None,
        }
    }

    fn receipt_identity(&self) -> (&str, &'static str) {
        match self {
            Self::Tool { digest, .. } => (digest, tool::SCHEMA_ID),
            Self::Card { digest, .. } => (digest, card::SCHEMA_ID),
            Self::Glow(package) => (package.digest(), glow::SCHEMA_ID),
            Self::Recipe { digest, .. } => (digest, recipe::SCHEMA_ID),
            Self::Reference { digest, .. } => (digest, reference::SCHEMA_ID),
        }
    }

    fn compare_test_line(&self, line: &str) -> ReceiptComparison {
        let (digest, schema) = self.receipt_identity();
        compare_receipt(line, digest, schema)
    }
}

fn package_digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn compare_receipt(line: &str, expected_digest: &str, expected_schema: &str) -> ReceiptComparison {
    use ReceiptComparison::{Invalid, Match, Mismatch};

    let pair = line.strip_suffix('\n').unwrap_or(line);
    let Some((family, _)) = expected_schema.rsplit_once('.') else { return Invalid };
    if pair.len() > 64 + 1 + family.len() + 1 + 10 {
        return Invalid;
    }
    let Some((digest, schema)) = pair.split_once(' ') else { return Invalid };
    if digest.len() != 64 || !digest.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return Invalid;
    }
    let Some(suffix) = schema.strip_prefix(family).and_then(|tail| tail.strip_prefix('.')) else { return Invalid };
    if suffix.starts_with(['0', '+']) || suffix.parse::<u32>().is_err() {
        return Invalid;
    }
    if digest == expected_digest && schema == expected_schema { Match } else { Mismatch }
}
