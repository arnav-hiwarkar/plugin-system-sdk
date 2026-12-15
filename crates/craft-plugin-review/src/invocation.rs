//! An offer describes one import. A grant lives only for one editor target.

use crate::{Review, Status, glow::ReceiptComparison, reference::Reference};
use serde::{Deserialize, Serialize};
use std::sync::{
    Arc, Weak,
    atomic::{AtomicBool, Ordering},
};

/// Data-only defaults, expressed in source pixels, 100 ms windows and unit gains.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Settings {
    Beacon { search: usize, threshold: f32, radius: f32, intensity: f32, color: [f32; 3], streak: f32, angle_degrees: f32, ring: f32 },
    Dialogue { hold_windows: usize, confirm_windows: usize, margin_db: f32 },
    Portrait { radius: usize, detail_gain: f32, tone_gain: f32 },
}

impl Settings {
    pub fn operation(self) -> Reference {
        match self {
            Self::Beacon { .. } => Reference::Beacon,
            Self::Dialogue { .. } => Reference::Dialogue,
            Self::Portrait { .. } => Reference::Portrait,
        }
    }
}

impl Reference {
    /// The same files that can be opened from disk. Importing one never starts a preview.
    pub fn bundled(self) -> &'static [u8] {
        match self {
            Self::Beacon => include_bytes!("../../../examples/reference/Beacon.craftplugin"),
            Self::Dialogue => include_bytes!("../../../examples/reference/Dialogue.craftplugin"),
            Self::Portrait => include_bytes!("../../../examples/reference/Portrait.craftplugin"),
        }
    }

    pub fn defaults(self) -> Settings {
        match self {
            Self::Beacon => Settings::Beacon {
                search: 0,
                threshold: 0.8,
                radius: 120.0,
                intensity: 1.5,
                color: [1.0, 0.86, 0.66],
                streak: 0.35,
                angle_degrees: 0.0,
                ring: 0.2,
            },
            Self::Dialogue => Settings::Dialogue { hold_windows: 5, confirm_windows: 3, margin_db: 1.7609125 },
            Self::Portrait => Settings::Portrait { radius: 3, detail_gain: 0.4, tone_gain: 1.0 },
        }
    }

    pub fn permission(self) -> &'static str {
        match self {
            Self::Beacon => "Read the selected layer to preview a light. Apply adds one editable effect.",
            Self::Dialogue => "Analyze two camera microphones. Apply changes video cuts only. Master audio stays unchanged.",
            Self::Portrait => "Read the selected layer pixels and mask. Apply changes color inside the mask and preserves opacity.",
        }
    }
}

/// UI summary. The private identity also distinguishes identical imports in different sessions.
#[derive(Clone, Debug)]
pub struct Offer {
    pub status: Status,
    pub permission: &'static str,
    pub settings: Settings,
    import: Weak<()>,
}

/// Single-use adoption right. Drop on Cancel. T must identify the document, selection and content revision.
#[derive(Debug)]
pub struct Grant<T> {
    import: Weak<()>,
    target: T,
    settings: Settings,
    cancelled: AtomicBool,
}

const STALE: &str = "The package or target changed. Review again. Nothing was applied.";

impl Review {
    /// Negotiate only the operation that this native adapter can perform.
    pub fn offer(&self, supported: Reference) -> Result<Offer, String> {
        let import = self.0.as_ref().ok_or("Import a package for review first.")?;
        let settings = import.package.settings().ok_or("Glow is available for receipt review only.")?;
        let wanted = settings.operation();
        if wanted != supported {
            return Err(format!("{} needs {}. Choose a {} package.", wanted.name(), wanted.host(), supported.name()));
        }
        Ok(Offer { status: import.status(), permission: wanted.permission(), settings, import: Arc::downgrade(&import.identity) })
    }

    /// Call from explicit consent only. A receipt comparison alone never takes this step.
    pub fn enable<T: PartialEq>(&self, offer: &Offer, target: T) -> Result<Grant<T>, String> {
        let current = self.offer(offer.settings.operation())?;
        if !current.import.ptr_eq(&offer.import)
            || current.status != offer.status
            || current.settings != offer.settings
            || current.permission != offer.permission
        {
            return Err(STALE.into());
        }
        if matches!(current.status.comparison, Some(ReceiptComparison::Invalid | ReceiptComparison::Mismatch)) {
            return Err("Receipt did not match. Review the file again.".into());
        }
        Ok(Grant { import: current.import, target, settings: current.settings, cancelled: AtomicBool::new(false) })
    }
}

impl<T: PartialEq> Grant<T> {
    /// Recheck before reading input and when returning a private result. A failed check is terminal.
    pub fn check(&self, review: &Review, current: &T) -> Result<Settings, String> {
        if self.cancelled.load(Ordering::Acquire)
            || !review.0.as_ref().is_some_and(|i| self.import.ptr_eq(&Arc::downgrade(&i.identity)))
            || current != &self.target
        {
            self.cancel();
            return Err(STALE.into());
        }
        Ok(self.settings)
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    /// Consume immediately before native adoption, under the same editor write access as the edit.
    pub fn finish(self, review: &Review, current: &T) -> Result<(), String> {
        self.check(review, current).map(drop)
    }
}
