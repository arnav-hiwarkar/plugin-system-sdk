//! Each editor selects a specific adapter contract. Extending a contract requires
//! a new explicit opt-in. Target checks and consent remain in the native editor.

use crate::{Capabilities, Offer, Review, reference::Reference};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Adapter {
    EffectLayerV1,
    EffectLayerV2,
    EffectLayerV3,
    EffectLayerV4,
    FilmClipV1,
    FilmClipV2,
    FilmClipV3,
    FilmClipV4,
    FilmDialogueV1,
    FilmDialogueV2,
    FilmDialogueV3,
    PhotoSelectionV1,
    PhotoSelectionV2,
    PhotoSelectionV3,
    PhotoSelectionV4,
}

#[derive(Clone, Copy, PartialEq)]
enum Surface {
    Layer,
    Clip,
    DialoguePicker,
    Selection,
}

impl Adapter {
    fn surface(self) -> Surface {
        use Adapter::*;
        match self {
            EffectLayerV1 | EffectLayerV2 | EffectLayerV3 | EffectLayerV4 => Surface::Layer,
            FilmClipV1 | FilmClipV2 | FilmClipV3 | FilmClipV4 => Surface::Clip,
            FilmDialogueV1 | FilmDialogueV2 | FilmDialogueV3 => Surface::DialoguePicker,
            PhotoSelectionV1 | PhotoSelectionV2 | PhotoSelectionV3 | PhotoSelectionV4 => Surface::Selection,
        }
    }

    pub fn operations(self) -> &'static [Reference] {
        use Reference::*;
        match self.surface() {
            Surface::Layer => &[Beacon, Grade, Formation, Drift],
            Surface::Clip => &[Grade, Pulse],
            Surface::DialoguePicker => &[Dialogue],
            Surface::Selection => &[Portrait, Grade, Mend],
        }
    }

    pub fn capabilities(self) -> Capabilities {
        use Adapter::*;
        let layer = self.surface() == Surface::Layer;
        let photo = self.surface() == Surface::Selection;
        let clip = self.surface() == Surface::Clip;
        Capabilities {
            field_v1: true,
            field_v2: true,
            field_v3: true,
            variations: true,
            sliders: true,
            discrete: matches!(
                self,
                EffectLayerV3 | EffectLayerV4 | FilmClipV3 | FilmClipV4 | FilmDialogueV2 | FilmDialogueV3 | PhotoSelectionV3 | PhotoSelectionV4
            ),
            colors: photo || layer || clip,
            lut: photo || layer || clip,
            outputs: layer || clip,
            tool_defaults: matches!(self, EffectLayerV4 | FilmDialogueV3),
            raster: photo,
            reference: self == PhotoSelectionV4,
            uv: self == PhotoSelectionV4,
            neighbors: self == FilmClipV4,
            offset_samples: matches!(self, PhotoSelectionV2 | PhotoSelectionV3 | PhotoSelectionV4),
            frame_signals: matches!(self, FilmClipV2 | FilmClipV3 | FilmClipV4),
            object_time: matches!(self, EffectLayerV2 | EffectLayerV3 | EffectLayerV4),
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
        [EffectLayerV4, FilmClipV4, FilmDialogueV3, PhotoSelectionV4]
            .into_iter()
            .filter(|adapter| adapter.operations().contains(&op))
            .map(|adapter| {
                let (editor, menu) = match adapter.surface() {
                    Surface::Layer => ("EffectCraft", "Effect → Plugin Package…"),
                    Surface::Clip => ("FilmCraft", "Clip → Color Grade Plugin…"),
                    Surface::DialoguePicker => ("FilmCraft", "Clip → Multi-Camera → Dialogue…"),
                    Surface::Selection => ("PhotoCraft", "Filter → Plugins → Plugin Package…"),
                };
                let selection = match (adapter.surface(), op) {
                    (Surface::Layer, Formation) if self.required.object_time => {
                        "Select a layer at least two frames long in an Advanced 3D composition."
                    }
                    (Surface::Layer, Formation) => "Select a layer in an Advanced 3D composition.",
                    (Surface::Layer, Grade) => "Select one visible unlocked layer in an SDR composition.",
                    (Surface::Layer, Drift) => "Select one visible unlocked layer at least two frames long.",
                    (Surface::Layer, Beacon) if self.required.field_v1 => "Select one visible unlocked layer at least two frames long.",
                    (Surface::Layer, _) => "Select one visible unlocked layer.",
                    (Surface::Clip, Pulse) => "Select a 3–360 frame Rec.709 clip at the playhead.",
                    (Surface::Clip, _) => "Select a Rec.709 clip at the playhead.",
                    (Surface::DialoguePicker, _) => "Select a two-camera clip with aligned microphones in a 48 kHz sequence.",
                    (Surface::Selection, Portrait) if self.required.reference => {
                        "Select target pixels and choose a second RGB8 reference layer before enabling."
                    }
                    (Surface::Selection, Mend) => "Select the repair and opaque surroundings on a plain RGB8 root layer.",
                    (Surface::Selection, _) => "Select pixels on an unlocked RGB8 layer.",
                };
                let compatible = adapter.capabilities().check(self.required).map_err(|reason| match (adapter.surface(), op) {
                    (Surface::Layer, Beacon) if self.required.pressure => format!("{reason} Bake the brush pack at a fixed pressure."),
                    (Surface::DialoguePicker, _) if self.required.colors => format!("{reason} Use sliders or fixed vectors for microphone weights."),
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
