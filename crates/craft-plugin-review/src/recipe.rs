//! Data-only authoring. A release number identifies the author's build. The API selects its semantics.

use crate::{Settings, carrier, glow::MAX_DECLARATION};
use craft_ext_core::id::ExtensionId;
use serde::{Deserialize, Serialize};

pub const SCHEMA_ID: &str = "craft.recipe.1";
pub const API: [u16; 2] = [1, 37];
pub use craft_brush_pack::{BrushSpec, MAX_PACK_BYTES, MAX_POINTS, Pack, PackFile, StrokePoint, holdout::Holdout};
pub use craft_field::{
    Appearance, CameraFrame, ComputePlan, Field, FieldInfo, FrameSignals, Node, PlanCost, PortraitPlan, RasterRow, Timeline, audio,
    drift::Drift,
    formation::{Formation, Instance, Solid},
    grade::{Grade, Lut},
    motion::{LayerPlane, Motion, Simulation},
    optics,
    timing::{Timing, TimingMode, TimingStep},
};

/// Optional starting values for host tools. No camera, media, object identifier or authorization is stored.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum ToolDefaults {
    Rig { distance_zoom: f32, follow: bool, face: bool, group: bool, segments: u16 },
    Regions { floor_db: f32, overlap_db: f32, min_windows: usize },
}

impl ToolDefaults {
    pub fn validate(self, settings: Settings) -> Result<(), &'static str> {
        match (self, settings) {
            (Self::Rig { distance_zoom, segments, .. }, Settings::Formation(_)) => {
                if !(0.1..=20.0).contains(&distance_zoom) || !(8..=64).contains(&segments) {
                    return Err("Use a distance from 0.1 to 20 times zoom and 8–64 segments.");
                }
            }
            (Self::Regions { floor_db, overlap_db, min_windows }, Settings::Dialogue { .. }) => {
                if !(-90.0..=-6.0).contains(&floor_db) || !(0.0..=24.0).contains(&overlap_db) || !(1..=100).contains(&min_windows) {
                    return Err("Use a floor from -90 to -6 dBFS, 0–24 dB overlap and 1–100 windows.");
                }
            }
            _ => return Err("Use Rig with Formation or Regions with Dialogue."),
        }
        Ok(())
    }

    pub fn description(self) -> String {
        match self {
            Self::Rig { distance_zoom, follow, face, group, segments } => {
                let placement = if follow { "follow" } else { "fixed" };
                let angle = if face { "camera angles" } else { "world angles" };
                let parent = if group { "grouped" } else { "separate" };
                format!("Solids {parent}, {segments} segments · if camera enabled, {distance_zoom}× zoom, {placement}, {angle}")
            }
            Self::Regions { floor_db, overlap_db, min_windows } => {
                format!("Optional markers · floor {floor_db} dBFS, overlap {overlap_db} dB, minimum {} ms", min_windows.saturating_mul(100))
            }
        }
    }
}

/// A declaration can be edited in JSON or built from the typed SDK. Only validated bytes cross into review.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub schema: String,
    pub id: ExtensionId,
    pub version: [u32; 3],
    pub api: [u16; 2],
    pub settings: Settings,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<Field>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brushes: Option<PackFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sliders: Vec<crate::Slider>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colors: Vec<crate::ColorBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lut: Option<Lut>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variations: Vec<crate::Variation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<ToolDefaults>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub layout: std::collections::BTreeMap<String, crate::ControlStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub optics: Option<craft_field::optics::Optics>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub simulation: Option<craft_field::motion::Simulation>,
}

impl Recipe {
    pub fn new(id: &str, version: [u32; 3], settings: Settings) -> Result<Self, String> {
        let id = ExtensionId::new(id).map_err(|e| e.to_string())?;
        let recipe = Self {
            schema: SCHEMA_ID.into(),
            id,
            version,
            api: API,
            settings,
            field: None,
            brushes: None,
            sliders: Vec::new(),
            colors: Vec::new(),
            lut: None,
            optics: None,
            simulation: None,
            variations: Vec::new(),
            tool: None,
            layout: Default::default(),
        };
        recipe.validate()?;
        Ok(recipe)
    }

    /// Parse author source without running a compiler, build script or guest.
    pub fn parse(source: &[u8]) -> Result<Self, String> {
        if source.len() > MAX_DECLARATION {
            return Err("Recipe exceeds 64 KiB.".into());
        }
        let recipe: Self = serde_json::from_slice(source).map_err(|e| format!("Invalid recipe. {e}"))?;
        recipe.validate()?;
        Ok(recipe)
    }

    /// Encode one deterministic stored member. Always validate again after author edits.
    pub fn pack(&self) -> Result<Vec<u8>, String> {
        self.validate()?;
        carrier::recipe(self)
    }

    pub(crate) fn read_member(data: &[u8]) -> Result<Self, String> {
        let recipe = Self::parse(data)?;
        if serde_json::to_vec(&recipe).map_err(|e| e.to_string())? != data {
            return Err("Repack this recipe with craft-ext to produce canonical bytes.".into());
        }
        Ok(recipe)
    }

    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.schema != SCHEMA_ID {
            return Err("Unsupported recipe schema. Expected craft.recipe.1.".into());
        }
        if self.id.in_first_party_namespace() {
            return Err("Use your own package ID outside the reserved Craft namespaces.".into());
        }
        let [major, minor] = self.api;
        if major != API[0] || minor > API[1] {
            return Err(format!("Recipe requires API {major}.{minor}. This kit supports {}.{}.", API[0], API[1]));
        }
        if self.settings.large_scene() && minor < 25 {
            return Err("Larger formations and particle counts require recipe API 1.25.".into());
        }
        if let Settings::Formation(layout) = self.settings {
            layout.admit_motion(self.simulation.is_some() || self.field.as_ref().is_some_and(Field::uses_time))?;
        }
        if let Some(tool) = self.tool {
            if minor < 23 {
                return Err("Native tool defaults require recipe API 1.23.".into());
            }
            tool.validate(self.settings)?;
        }
        if let Settings::Timing(op) = self.settings {
            if minor < 33 {
                return Err("Timeline edits require recipe API 1.33.".into());
            }
            if op.mode.transfer() && self.field.is_some() {
                return Err("Direct key transfers cannot run a program.".into());
            }
        }
        if matches!(self.settings, Settings::Motion(_)) && minor < 28 {
            return Err("Layer motion needs recipe API 1.28.".into());
        }
        if let Some(sim) = self.simulation {
            sim.validate()?;
            match self.settings {
                Settings::Motion(m) if sim.layer_radius.is_some() => {
                    if minor < 31 || m.text_only {
                        return Err("Disc contacts need API 1.31 and whole-layer Motion with text-only mode off.".into());
                    }
                }
                Settings::Formation(layout) if sim.layer_radius.is_none() => {
                    if minor < 28 || self.field.as_ref().is_some_and(Field::uses_time) {
                        return Err("Use a static starting layout and API 1.28 for physics.".into());
                    }
                    if sim.pin_first && layout.count < 2 {
                        return Err("An anchored simulation needs at least two bodies.".into());
                    }
                }
                _ => return Err("Choose v1 simulation on Formation or v2 on whole-layer Motion.".into()),
            }
        }
        if let Some(plan) = &self.optics {
            if minor < 27 || !matches!(self.settings, Settings::Grade { .. }) || self.lut.is_some() {
                return Err("Use optics with Grade on API 1.27 or newer, without an embedded LUT.".into());
            }
            plan.validate()?;
            if plan.version >= 7 && minor < 37 {
                return Err("Aperture glow needs optics v7 and API 1.37.".into());
            }
            if plan.version >= 6 && minor < 35 {
                return Err("Gradient contours need optics v6 and API 1.35.".into());
            }
            if plan.version >= 5 && minor < 34 {
                return Err("Lens and grain need optics v5 and API 1.34.".into());
            }
            if plan.version >= 4 && minor < 32 {
                return Err("Diffusion needs optics v4 and API 1.32.".into());
            }
            if plan.version >= 3 && minor < 30 {
                return Err("Optics v3 needs API 1.30 for line screens and soft glow.".into());
            }
            if plan.version >= 2 && minor < 29 {
                return Err("Optics v2 needs API 1.29 for custom kernels.".into());
            }
        }
        if self.lut.is_some() && (minor < 12 || !matches!(self.settings, Settings::Grade { .. })) {
            return Err("Embedded 3D tables require a Grade recipe using API 1.12 or later.".into());
        }
        if minor < 8 && matches!(self.settings, Settings::Drift(_)) {
            return Err("Drift requires recipe API 1.8.".into());
        }
        if minor < 7 && matches!(self.settings, Settings::Pulse { .. }) {
            return Err("Exposure correction requires recipe API 1.7.".into());
        }
        if minor < 6 && matches!(self.settings, Settings::Formation(_)) {
            return Err("3D placement requires recipe API 1.6.".into());
        }
        if minor < 5 && matches!(self.settings, Settings::Mend { .. }) {
            return Err("Selected donor repair requires recipe API 1.5.".into());
        }
        if minor < 4 && matches!(self.settings, Settings::Grade { .. }) {
            return Err("Color grades require recipe API 1.4.".into());
        }
        if let Some(field) = &self.field {
            if field.version >= 13 && minor < 36 {
                return Err("Field v13 requires recipe API 1.36.".into());
            }
            if field.version >= 12 && minor < 25 {
                return Err("Field v12 requires recipe API 1.25.".into());
            }
            if field.version >= 11 && minor < 24 {
                return Err("Extended field math requires recipe API 1.24.".into());
            }
            if field.version >= 9 && minor < 22 {
                return Err("Reference layers, selection UV and neighboring frames require API 1.22.".into());
            }
            if field.uses_time() && (minor < 20 || !matches!(self.settings, Settings::Formation(_))) {
                return Err("Object time requires Formation with recipe API 1.20.".into());
            }
            if field.uses_meter() && (minor < 19 || !matches!(self.settings, Settings::Pulse { .. })) {
                return Err("Frame measurements require Pulse with recipe API 1.19.".into());
            }
            if field.version == 6 && minor < 18 {
                return Err("Selected offset samples require recipe API 1.18.".into());
            }
            if field.has_outputs() {
                match self.settings {
                    Settings::Dialogue { .. } if minor >= 26 => {}
                    Settings::Dialogue { .. } => return Err("Dialogue volume envelopes require API 1.26.".into()),
                    Settings::Pulse { .. } if minor >= 15 => {}
                    Settings::Pulse { .. } => return Err("Pulse color outputs require recipe API 1.15.".into()),
                    Settings::Beacon { .. } | Settings::Formation(_) if minor >= 14 => {}
                    _ => return Err("Use multiple outputs with Formation or Beacon at API 1.14, or Pulse at API 1.15.".into()),
                }
            }
            if field.version == 3 && minor < 13 {
                return Err("Vector fields v3 require recipe API 1.13.".into());
            }
            if field.version == 2 && minor < 9 {
                return Err("Vector fields v2 require recipe API 1.9.".into());
            }
            let portrait = matches!(self.settings, Settings::Portrait { .. });
            if minor < 1 || (minor < 2 && (!portrait || field.nodes.iter().any(|n| matches!(n, Node::Div(..) | Node::Sin(_))))) {
                return Err("Use API 1.1 for pixel fields, 1.2 for motion, microphone weighting, Div or Sin.".into());
            }
            if field.uses_raster() && (!portrait || minor < 16) {
                return Err("Selected raster inputs require Portrait with recipe API 1.16.".into());
            }
            if !portrait && field.nodes.contains(&Node::Position) {
                return Err("Position is available only for spatial pixel operations. Use Source in this adapter.".into());
            }
            field.validate()?;
        }
        if let Some(brushes) = &self.brushes {
            match self.settings {
                Settings::Portrait { .. } | Settings::Mend { .. } if minor >= 1 => {}
                Settings::Beacon { .. } if minor >= 10 => {}
                Settings::Beacon { .. } => return Err("Light holdouts require recipe API 1.10.".into()),
                _ => return Err("Use a brush pack with Portrait, Mend or Beacon.".into()),
            }
            brushes.bind(&craft_brush_pack::KNOWN_CAPABILITIES).map_err(|e| format!("Invalid brush pack. {e:?}"))?;
        }
        self.resolve_variations(&self.controls()?, &self.colors()?)?;
        self.settings.validate()
    }
}

impl Settings {
    pub fn large_scene(self) -> bool {
        match self {
            Self::Formation(f) => f.count > Formation::LEGACY_LIMIT,
            Self::Drift(d) => d.count > Drift::LEGACY_LIMIT,
            _ => false,
        }
    }

    pub(crate) fn bake_grade(self, field: Option<&Field>, lut: Option<&Lut>) -> Result<Grade, String> {
        let Self::Grade { contrast, saturation, strength } = self else {
            return Err("Use grade controls.".into());
        };
        Grade::bake_with(field, lut, contrast, saturation, strength).map_err(str::to_owned)
    }

    /// Validate edited native controls against the same ranges as authored packages.
    pub fn validate(self) -> Result<(), String> {
        let unit = |v: f32| (0.0..=1.0).contains(&v);
        let valid = match self {
            Settings::Beacon { search, threshold, radius, intensity, color, streak, angle_degrees, ring } => {
                search <= 512
                    && (0.0..=16.0).contains(&threshold)
                    && (0.5..=512.0).contains(&radius)
                    && (0.0..=16.0).contains(&intensity)
                    && color.into_iter().all(unit)
                    && unit(streak)
                    && (-360.0..=360.0).contains(&angle_degrees)
                    && unit(ring)
            }
            Settings::Dialogue { hold_windows, confirm_windows, margin_db } => {
                (5..=100).contains(&hold_windows) && (1..=hold_windows).contains(&confirm_windows) && (0.0..=24.0).contains(&margin_db)
            }
            Settings::Mend { reach, texture, strength } => (1..=128).contains(&reach) && unit(texture) && unit(strength),
            Settings::Formation(layout) => return layout.validate().map_err(str::to_owned),
            Settings::Pulse { radius, max_stops, cut, strength } => {
                (1..=12).contains(&radius) && (0.01..=1.5).contains(&max_stops) && (0.05..=2.0).contains(&cut) && unit(strength)
            }
            Settings::Timing(t) => return t.validate().map_err(str::to_owned),
            Settings::Motion(m) => return m.validate().map_err(str::to_owned),
            Settings::Drift(drift) => return drift.validate().map_err(str::to_owned),
            Settings::Grade { contrast, saturation, strength } => unit(strength) && [contrast, saturation].iter().all(|v| (0.0..=2.0).contains(v)),
            Settings::Portrait { radius, detail_gain, tone_gain } => {
                (1..=8).contains(&radius) && (0.0..=2.0).contains(&detail_gain) && (0.0..=2.0).contains(&tone_gain)
            }
        };
        if !valid {
            return Err(format!("{} settings exceed the supported range.", self.operation().name()));
        }
        Ok(())
    }
}
