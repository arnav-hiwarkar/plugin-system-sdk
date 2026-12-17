//! Each editor selects a specific adapter contract. Extending a contract requires
//! a new explicit opt-in. Target checks and consent remain in the native editor.

use crate::{Capabilities, Offer, Review, reference::Reference};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Adapter {
    EffectLayerV1,
    EffectLayerV2,
    EffectLayerV3,
    EffectLayerV4,
    EffectLayerV5,
    EffectLayerV6,
    EffectLayerV16,
    EffectLayerV17,
    EffectLayerV15,
    EffectLayerV14,
    EffectLayerV13,
    EffectLayerV12,
    EffectLayerV11,
    EffectLayerV10,
    EffectLayerV9,
    EffectLayerV8,
    EffectLayerV7,
    FilmClipV1,
    FilmClipV2,
    FilmClipV3,
    FilmClipV4,
    FilmClipV5,
    FilmClipV6,
    FilmClipV16,
    FilmClipV17,
    FilmClipV15,
    FilmClipV14,
    FilmClipV12,
    FilmClipV10,
    FilmClipV9,
    FilmClipV8,
    FilmClipV7,
    FilmDialogueV1,
    FilmDialogueV2,
    FilmDialogueV3,
    FilmDialogueV4,
    FilmDialogueV5,
    FilmDialogueV6,
    FilmDialogueV8,
    FilmDialogueV9,
    PhotoSelectionV1,
    PhotoSelectionV2,
    PhotoSelectionV3,
    PhotoSelectionV4,
    PhotoSelectionV5,
    PhotoSelectionV6,
    PhotoSelectionV16,
    PhotoSelectionV17,
    PhotoSelectionV15,
    PhotoSelectionV14,
    PhotoSelectionV12,
    PhotoSelectionV10,
    PhotoSelectionV9,
    PhotoSelectionV8,
    PhotoSelectionV7,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Surface {
    Layer,
    Clip,
    DialoguePicker,
    Selection,
}

impl Adapter {
    /// Selection picker used by the current author tools and PhotoCraft.
    pub const CURRENT_PHOTO: Self = Self::PhotoSelectionV17;

    fn contract(self) -> (Surface, u8) {
        use Adapter::*;
        match self {
            EffectLayerV1 => (Surface::Layer, 1),
            EffectLayerV2 => (Surface::Layer, 2),
            EffectLayerV3 => (Surface::Layer, 3),
            EffectLayerV4 => (Surface::Layer, 4),
            EffectLayerV6 => (Surface::Layer, 6),
            EffectLayerV17 => (Surface::Layer, 17),
            EffectLayerV16 => (Surface::Layer, 16),
            EffectLayerV15 => (Surface::Layer, 15),
            EffectLayerV14 => (Surface::Layer, 14),
            EffectLayerV13 => (Surface::Layer, 13),
            EffectLayerV12 => (Surface::Layer, 12),
            EffectLayerV11 => (Surface::Layer, 11),
            EffectLayerV10 => (Surface::Layer, 10),
            EffectLayerV9 => (Surface::Layer, 9),
            EffectLayerV8 => (Surface::Layer, 8),
            EffectLayerV7 => (Surface::Layer, 7),
            EffectLayerV5 => (Surface::Layer, 5),
            FilmClipV1 => (Surface::Clip, 1),
            FilmClipV2 => (Surface::Clip, 2),
            FilmClipV3 => (Surface::Clip, 3),
            FilmClipV4 => (Surface::Clip, 4),
            FilmClipV6 => (Surface::Clip, 6),
            FilmClipV17 => (Surface::Clip, 17),
            FilmClipV16 => (Surface::Clip, 16),
            FilmClipV15 => (Surface::Clip, 15),
            FilmClipV14 => (Surface::Clip, 14),
            FilmClipV12 => (Surface::Clip, 12),
            FilmClipV10 => (Surface::Clip, 10),
            FilmClipV9 => (Surface::Clip, 9),
            FilmClipV8 => (Surface::Clip, 8),
            FilmClipV7 => (Surface::Clip, 7),
            FilmClipV5 => (Surface::Clip, 5),
            FilmDialogueV1 => (Surface::DialoguePicker, 1),
            FilmDialogueV2 => (Surface::DialoguePicker, 2),
            FilmDialogueV3 => (Surface::DialoguePicker, 3),
            FilmDialogueV6 => (Surface::DialoguePicker, 6),
            FilmDialogueV8 => (Surface::DialoguePicker, 8),
            FilmDialogueV9 => (Surface::DialoguePicker, 9),
            FilmDialogueV5 => (Surface::DialoguePicker, 5),
            FilmDialogueV4 => (Surface::DialoguePicker, 4),
            PhotoSelectionV1 => (Surface::Selection, 1),
            PhotoSelectionV2 => (Surface::Selection, 2),
            PhotoSelectionV3 => (Surface::Selection, 3),
            PhotoSelectionV4 => (Surface::Selection, 4),
            PhotoSelectionV6 => (Surface::Selection, 6),
            PhotoSelectionV17 => (Surface::Selection, 17),
            PhotoSelectionV16 => (Surface::Selection, 16),
            PhotoSelectionV15 => (Surface::Selection, 15),
            PhotoSelectionV14 => (Surface::Selection, 14),
            PhotoSelectionV12 => (Surface::Selection, 12),
            PhotoSelectionV10 => (Surface::Selection, 10),
            PhotoSelectionV9 => (Surface::Selection, 9),
            PhotoSelectionV8 => (Surface::Selection, 8),
            PhotoSelectionV7 => (Surface::Selection, 7),
            PhotoSelectionV5 => (Surface::Selection, 5),
        }
    }
    pub(super) fn surface(self) -> Surface {
        self.contract().0
    }

    pub fn operations(self) -> &'static [Reference] {
        use Reference::*;
        match self.surface() {
            Surface::Layer if self.contract().1 >= 13 => &[Beacon, Grade, Formation, Drift, Motion, Timing],
            Surface::Layer if self.contract().1 >= 8 => &[Beacon, Grade, Formation, Drift, Motion],
            Surface::Layer => &[Beacon, Grade, Formation, Drift],
            Surface::Clip => &[Grade, Pulse],
            Surface::DialoguePicker => &[Dialogue],
            Surface::Selection => &[Portrait, Grade, Mend],
        }
    }

    pub fn capabilities(self) -> Capabilities {
        let (surface, revision) = self.contract();
        let layer = surface == Surface::Layer;
        let photo = surface == Surface::Selection;
        let clip = surface == Surface::Clip;
        let dialogue = surface == Surface::DialoguePicker;
        Capabilities {
            field_v1: true,
            field_v2: true,
            field_v3: true,
            expanded_program: revision >= if dialogue { 5 } else { 6 },
            timing: layer && revision >= 13,
            motion: layer && revision >= 8,
            panel_tools: revision >= 9,
            workspace: !dialogue && revision >= 16,
            long_program: !dialogue && revision >= 16,
            conditional_controls: revision >= 8,
            layer_contacts: layer && revision >= 11,
            simulation: layer && revision >= 8,
            large_scene: layer && revision >= 6,
            extended_math: revision >= if dialogue { 4 } else { 5 },
            variations: true,
            sliders: true,
            discrete: revision >= if dialogue { 2 } else { 3 },
            colors: photo || layer || clip,
            lut: photo || layer || clip,
            optics_v7: (layer || photo || clip) && revision >= 17,
            optics_v6: (layer || photo || clip) && revision >= 15,
            optics_v5: (layer || photo || clip) && revision >= 14,
            optics_v4: (layer || photo || clip) && revision >= 12,
            optics_v3: (layer || photo || clip) && revision >= 10,
            convolution: (layer || photo || clip) && revision >= 9,
            optics: (layer || photo || clip) && revision >= 7,
            outputs: layer || clip || (dialogue && revision >= 6),
            tool_defaults: (layer && revision >= 4) || (dialogue && revision >= 3),
            raster: photo,
            reference: photo && revision >= 4,
            second_reference: photo && revision >= 6,
            uv: photo && revision >= 4,
            neighbors: clip && revision >= 4,
            offset_samples: photo && revision >= 2,
            frame_signals: clip && revision >= 2,
            object_time: layer && revision >= 2,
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
#[derive(Clone, Debug)]
pub struct Destination {
    pub adapter: Adapter,
    pub editor: &'static str,
    pub menu: &'static str,
    pub selection: &'static str,
    pub compatible: Result<(), String>,
}

pub(crate) const CURRENT: [Adapter; 4] = [Adapter::EffectLayerV17, Adapter::FilmClipV17, Adapter::FilmDialogueV9, Adapter::CURRENT_PHOTO];
impl Offer {
    pub fn destinations(&self) -> Vec<Destination> {
        use Reference::*;
        let op = self.settings.operation();
        CURRENT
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
                    (Surface::Layer,Grade) if self.required.optics=>"Select one visible, unlocked, non-adjustment layer up to 9 Mi pixels in a supported working space.",
                    (Surface::Layer, Grade) => "Select one visible unlocked layer in an SDR composition.",
                    (Surface::Layer,Timing) if matches!(self.settings,crate::Settings::Timing(t) if t.mode.keys())=>"Select transform keys on unlocked layers in order.",
                    (Surface::Layer,Timing)=>"Select up to 32 unlocked layers in order.",
                    (Surface::Layer,Motion) if self.required.layer_contacts=>"Select 1–12 unparented 2D layers with unkeyed pivots above the floor. Anchored motion needs two.",
                    (Surface::Layer,Motion) if matches!(self.settings,crate::Settings::Motion(m) if m.text_only)=>"Select one to twelve eligible text layers.",
                    (Surface::Layer,Motion)=>"Select one to twelve eligible layers.",
                    (Surface::Layer, Drift) => "Select one visible unlocked layer at least two frames long.",
                    (Surface::Layer, Beacon) if self.required.field_v1 => "Select one visible unlocked layer at least two frames long.",
                    (Surface::Layer, _) => "Select one visible unlocked layer.",
                    (Surface::Clip, Grade) if self.required.optics => "Select an online local movie or still at the playhead in Rec.709 or Rec.2020.",
                    (Surface::Selection, Grade) if self.required.optics => "Select supported sRGB or Display P3 raster pixels, or a float raster with an embedded linear sRGB profile.",
                    (Surface::Clip, Pulse) => "Select a 3–360 frame Rec.709 clip at the playhead.",
                    (Surface::Clip, _) => "Select a Rec.709 clip at the playhead.",
                    (Surface::DialoguePicker, _) if self.required.outputs => "Select a two-camera clip and optionally one overlapping audio clip with static Volume. Authorize each input and any Volume edit separately.",
                    (Surface::DialoguePicker, _) => "Select a two-camera clip with aligned microphones in a 48 kHz sequence.",
                    (Surface::Selection, Portrait) if self.required.second_reference => {
                        "Select target pixels and choose two distinct read-only RGB8 references before enabling."
                    }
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
