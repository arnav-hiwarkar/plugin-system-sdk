//! Each editor selects a specific adapter contract. Extending a contract requires
//! a new explicit opt-in. Target checks and consent remain in the native editor.

use crate::{Capabilities, Offer, Review, reference::Reference};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Adapter {
    EffectLayerV1,
    EffectLayerV2,
    FilmClipV1,
    FilmClipV2,
    FilmDialogueV1,
    PhotoSelectionV1,
    PhotoSelectionV2,
}

impl Adapter {
    pub fn operations(self) -> &'static [Reference] {
        use Reference::*;
        match self {
            Self::EffectLayerV1 | Self::EffectLayerV2 => &[Beacon, Grade, Formation, Drift],
            Self::FilmClipV1 | Self::FilmClipV2 => &[Grade, Pulse],
            Self::FilmDialogueV1 => &[Dialogue],
            Self::PhotoSelectionV1 | Self::PhotoSelectionV2 => &[Portrait, Grade, Mend],
        }
    }

    pub fn capabilities(self) -> Capabilities {
        use Adapter::*;
        let layer = matches!(self, EffectLayerV1 | EffectLayerV2);
        let photo = matches!(self, PhotoSelectionV1 | PhotoSelectionV2);
        Capabilities {
            field_v1: true,
            field_v2: true,
            field_v3: true,
            variations: true,
            sliders: true,
            colors: photo || layer || matches!(self, FilmClipV1 | FilmClipV2),
            lut: photo || layer || matches!(self, FilmClipV1 | FilmClipV2),
            outputs: layer || matches!(self, FilmClipV1 | FilmClipV2),
            raster: photo,
            offset_samples: self == PhotoSelectionV2,
            frame_signals: self == FilmClipV2,
            object_time: self == EffectLayerV2,
            mask_paint: photo || layer,
            pressure: photo,
        }
    }
}

impl Review {
    /// Check the imported package against a particular picker. No target access or grant.
    pub fn offer_for(&self, adapter: Adapter) -> Result<Offer, String> {
        self.offer_one_of(adapter.operations(), adapter.capabilities())
    }
}

/// A static package compatibility result. Native target conditions are evaluated only in the editor.
#[cfg(feature = "author")]
#[derive(Clone, Debug)]
pub struct Destination {
    pub adapter: Adapter,
    pub editor: &'static str,
    pub menu: &'static str,
    pub selection: &'static str,
    pub compatible: Result<(), String>,
}

#[cfg(feature = "author")]
impl Offer {
    pub fn destinations(&self) -> Vec<Destination> {
        use Adapter::*;
        use Reference::*;
        let op = self.settings.operation();
        [EffectLayerV2, FilmClipV2, FilmDialogueV1, PhotoSelectionV2]
            .into_iter()
            .filter(|adapter| adapter.operations().contains(&op))
            .map(|adapter| {
                let (editor, menu) = match adapter {
                    EffectLayerV1 | EffectLayerV2 => ("EffectCraft", "Effect → Plugin Package…"),
                    FilmClipV1 | FilmClipV2 => ("FilmCraft", "Clip → Color Grade Plugin…"),
                    FilmDialogueV1 => ("FilmCraft", "Clip → Multi-Camera → Dialogue…"),
                    PhotoSelectionV1 | PhotoSelectionV2 => ("PhotoCraft", "Filter → Plugins → Plugin Package…"),
                };
                let selection = match (adapter, op) {
                    (EffectLayerV1 | EffectLayerV2, Formation) if self.required.object_time => {
                        "Select a layer at least two frames long in an Advanced 3D composition."
                    }
                    (EffectLayerV1 | EffectLayerV2, Formation) => "Select a layer in an Advanced 3D composition.",
                    (EffectLayerV1 | EffectLayerV2, Grade) => "Select one visible unlocked layer in an SDR composition.",
                    (EffectLayerV1 | EffectLayerV2, Drift) => "Select one visible unlocked layer at least two frames long.",
                    (EffectLayerV1 | EffectLayerV2, Beacon) if self.required.field_v1 => {
                        "Select one visible unlocked layer at least two frames long."
                    }
                    (EffectLayerV1 | EffectLayerV2, _) => "Select one visible unlocked layer.",
                    (FilmClipV1 | FilmClipV2, Pulse) => "Select a 3–360 frame Rec.709 clip at the playhead.",
                    (FilmClipV1 | FilmClipV2, _) => "Select a Rec.709 clip at the playhead.",
                    (FilmDialogueV1, _) => "Select a two-camera clip with aligned microphones in a 48 kHz sequence.",
                    (PhotoSelectionV1 | PhotoSelectionV2, Mend) => "Select the repair and opaque surroundings on a plain RGB8 root layer.",
                    (PhotoSelectionV1 | PhotoSelectionV2, _) => "Select pixels on an unlocked RGB8 layer.",
                };
                let compatible = adapter.capabilities().check(self.required).map_err(|reason| match (adapter, op) {
                    (EffectLayerV1 | EffectLayerV2, Beacon) if self.required.pressure => format!("{reason} Bake the brush pack at a fixed pressure."),
                    (FilmDialogueV1, _) if self.required.colors => format!("{reason} Use sliders or fixed vectors for microphone weights."),
                    _ => reason,
                });
                Destination { adapter, editor, menu, selection, compatible }
            })
            .collect()
    }
}

#[cfg(feature = "author")]
impl crate::recipe::Recipe {
    /// Evaluate the same canonical bytes a user would open, without running any effect.
    pub fn destinations(&self) -> Result<Vec<Destination>, String> {
        let mut review = Review::default();
        review.import(&self.pack()?)?;
        Ok(review.offer_with(self.settings.operation(), Capabilities::ALL)?.destinations())
    }
}
