//! The shared, session-local review of one private Glow import. No installer or runtime.
#![forbid(unsafe_code)]

pub mod glow;

use glow::{Package, ReceiptComparison, SCHEMA_ID};
use serde::Serialize;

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
    package: Package,
    comparison: Option<ReceiptComparison>,
}

/// One per editor session. Holds its own bytes and never follows a source path.
#[derive(Debug, Default)]
pub struct Review(Option<Import>);

impl Review {
    /// Every attempt retires the previous import and its comparison, even when the new file is invalid.
    pub fn import(&mut self, bytes: &[u8]) -> Result<Status, String> {
        self.clear();
        let package = Package::read(bytes, SDK_PIN).map_err(|e| e.to_string())?;
        let import = self.0.insert(Import { package, comparison: None });
        Ok(import.status())
    }

    /// Replace the previous comparison, including on blank or malformed input.
    pub fn compare(&mut self, line: &str) -> Result<Status, String> {
        let import = self.0.as_mut().ok_or("Import a package for review first.")?;
        import.comparison = Some(import.package.compare_test_line(line));
        Ok(import.status())
    }

    pub fn status(&self) -> Option<Status> {
        self.0.as_ref().map(Import::status)
    }

    pub fn clear(&mut self) {
        self.0 = None;
    }
}

impl Import {
    fn status(&self) -> Status {
        Status {
            id: self.package.id().into(),
            version: self.package.version(),
            digest: self.package.digest().into(),
            schema: SCHEMA_ID,
            finishes: self.package.finishes().to_vec(),
            comparison: self.comparison,
            enabled: false,
        }
    }
}
