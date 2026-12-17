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
    Formation(crate::recipe::Formation),
    Pulse { radius: usize, max_stops: f32, cut: f32, strength: f32 },
    Drift(crate::recipe::Drift),
    Timing(crate::recipe::Timing),
    Motion(crate::recipe::Motion),
    Grade { contrast: f32, saturation: f32, strength: f32 },
    Mend { reach: usize, texture: f32, strength: f32 },
    Portrait { radius: usize, detail_gain: f32, tone_gain: f32 },
}

impl Settings {
    pub fn operation(self) -> Reference {
        match self {
            Self::Beacon { .. } => Reference::Beacon,
            Self::Dialogue { .. } => Reference::Dialogue,
            Self::Formation(_) => Reference::Formation,
            Self::Pulse { .. } => Reference::Pulse,
            Self::Drift(_) => Reference::Drift,
            Self::Timing(_) => Reference::Timing,
            Self::Motion(_) => Reference::Motion,
            Self::Grade { .. } => Reference::Grade,
            Self::Mend { .. } => Reference::Mend,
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
            Self::Formation => include_bytes!("../../../examples/reference/Formation.craftplugin"),
            Self::Pulse => include_bytes!("../../../examples/reference/Pulse.craftplugin"),
            Self::Timing => include_bytes!("../../../examples/reference/Timing.craftplugin"),
            Self::Motion => include_bytes!("../../../examples/reference/Motion.craftplugin"),
            Self::Drift => include_bytes!("../../../examples/reference/Drift.craftplugin"),
            Self::Grade => include_bytes!("../../../examples/reference/Grade.craftplugin"),
            Self::Mend => include_bytes!("../../../examples/reference/Mend.craftplugin"),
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
            Self::Formation => Settings::Formation(Default::default()),
            Self::Pulse => Settings::Pulse { radius: 4, max_stops: 0.45, cut: 0.42, strength: 0.8 },
            Self::Timing => Settings::Timing(Default::default()),
            Self::Motion => Settings::Motion(Default::default()),
            Self::Drift => Settings::Drift(Default::default()),
            Self::Grade => Settings::Grade { contrast: 1.12, saturation: 0.8, strength: 1.0 },
            Self::Mend => Settings::Mend { reach: 32, texture: 0.25, strength: 1.0 },
            Self::Portrait => Settings::Portrait { radius: 3, detail_gain: 0.4, tone_gain: 1.0 },
        }
    }

    pub fn permission(self) -> &'static str {
        match self {
            Self::Beacon => "Read the selected layer to preview a light. Apply adds one editable effect.",
            Self::Dialogue => {
                "Analyze two approved camera microphones for picture cuts or markers. Volume keys on one selected audio clip require separate permission. Apply only the reviewed edit."
            }
            Self::Formation => {
                "Preview up to 96 static solids over the selected layer span. Camera placement needs a separate choice. Apply can group solids under one 3D null."
            }
            Self::Pulse => {
                "Measure up to 360 frames of the selected clip. Apply adds editable exposure keys to this clip only. Audio stays unchanged."
            }
            Self::Timing => crate::recipe::Timing::default().mode.permission(),
            Self::Motion => "Preview position and opacity on the selected layers. Apply writes native transform keys only on those layers.",
            Self::Drift => "Preview animated lights over the selected layer. Apply adds one editable particle effect. Alpha is preserved.",
            Self::Grade => "Preview an RGB color transform. Apply changes color on this target only.",
            Self::Mend => "Read the selected layer and mask. Use only selected, unpainted donors. Apply adds a separate repair layer.",
            Self::Portrait => "Read the selected layer pixels and mask. Apply changes color inside the mask and preserves opacity.",
        }
    }
}

/// Extra input and computation supported by this particular adapter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Capabilities {
    pub field_v1: bool,
    pub field_v2: bool,
    pub field_v3: bool,
    pub extended_math: bool,
    pub large_scene: bool,
    pub expanded_program: bool,
    pub outputs: bool,
    pub raster: bool,
    pub reference: bool,
    pub second_reference: bool,
    pub uv: bool,
    pub neighbors: bool,
    pub offset_samples: bool,
    pub frame_signals: bool,
    pub object_time: bool,
    pub variations: bool,
    pub sliders: bool,
    pub discrete: bool,
    pub tool_defaults: bool,
    pub colors: bool,
    pub lut: bool,
    pub optics_v7: bool,
    pub optics_v6: bool,
    pub optics_v5: bool,
    pub optics_v4: bool,
    pub optics_v3: bool,
    pub convolution: bool,
    pub optics: bool,
    pub simulation: bool,
    pub layer_contacts: bool,
    pub panel_tools: bool,
    pub workspace: bool,
    pub long_program: bool,
    pub conditional_controls: bool,
    pub timing: bool,
    pub motion: bool,
    pub mask_paint: bool,
    pub pressure: bool,
}

impl Capabilities {
    pub const ALL: Self = Self {
        field_v1: true,
        field_v2: true,
        field_v3: true,
        extended_math: true,
        large_scene: true,
        expanded_program: true,
        outputs: true,
        raster: true,
        reference: true,
        second_reference: true,
        uv: true,
        neighbors: true,
        offset_samples: true,
        frame_signals: true,
        object_time: true,
        variations: true,
        sliders: true,
        discrete: true,
        tool_defaults: true,
        colors: true,
        lut: true,
        optics_v7: true,
        optics_v6: true,
        optics_v5: true,
        optics_v4: true,
        optics_v3: true,
        convolution: true,
        optics: true,
        simulation: true,
        layer_contacts: true,
        panel_tools: true,
        workspace: true,
        long_program: true,
        conditional_controls: true,
        timing: true,
        motion: true,
        mask_paint: true,
        pressure: true,
    };

    fn negotiate(self, package: &crate::ReviewedPackage) -> Result<Self, String> {
        let repair = matches!(package.settings(), Some(Settings::Mend { .. }));
        let recipe = match package {
            crate::ReviewedPackage::Recipe { recipe, .. } => Some(recipe),
            _ => None,
        };
        let field = recipe.and_then(|r| r.field.as_ref());
        let required = Self {
            field_v1: field.is_some(),
            field_v2: field.is_some_and(|f| f.version >= 2),
            field_v3: field.is_some_and(|f| f.version >= 3),
            expanded_program: field.is_some_and(|f| f.version >= 12)
                || recipe.is_some_and(|r| !r.layout.is_empty() || r.sliders.len() + r.colors.len() > 8 || r.colors.len() > 4),
            large_scene: recipe.is_some_and(|r| r.settings.large_scene()),
            extended_math: field.is_some_and(|f| f.version >= 11),
            outputs: field.is_some_and(craft_field::Field::has_outputs),
            variations: recipe.is_some_and(|r| !r.variations.is_empty()),
            raster: field.is_some_and(craft_field::Field::uses_raster),
            reference: field.is_some_and(craft_field::Field::uses_reference),
            second_reference: field.is_some_and(craft_field::Field::uses_second_reference),
            uv: field.is_some_and(|f| f.nodes.contains(&craft_field::Node::Uv)),
            neighbors: field.is_some_and(craft_field::Field::uses_neighbors),
            offset_samples: field.is_some_and(|f| f.nodes.iter().any(|n| matches!(n, craft_field::Node::Offset(_)))),
            frame_signals: field.is_some_and(craft_field::Field::uses_meter),
            object_time: field.is_some_and(craft_field::Field::uses_time) || recipe.is_some_and(|r| r.simulation.is_some()),
            workspace: recipe.is_some_and(|r| r.sliders.len() + r.colors.len() > 16 || r.layout.values().any(crate::ControlStyle::uses_workspace)),
            long_program: field.is_some_and(|f| f.version >= 13),
            panel_tools: recipe.is_some_and(|r| r.layout.values().any(crate::ControlStyle::uses_panel_tools)),
            conditional_controls: recipe.is_some_and(|r| r.layout.values().any(|s| s.when.is_some())),
            layer_contacts: recipe.is_some_and(|r| r.simulation.is_some_and(|s| s.layer_radius.is_some())),
            simulation: recipe.is_some_and(|r| r.simulation.is_some()),
            timing: matches!(package.settings(), Some(Settings::Timing(_))),
            motion: matches!(package.settings(), Some(Settings::Motion(_))),
            optics_v7: recipe.is_some_and(|r| r.optics.as_ref().is_some_and(|plan| plan.version >= 7)),
            optics_v6: recipe.is_some_and(|r| r.optics.as_ref().is_some_and(|plan| plan.version >= 6)),
            optics_v5: recipe.is_some_and(|r| r.optics.as_ref().is_some_and(|plan| plan.version >= 5)),
            optics_v4: recipe.is_some_and(|r| r.optics.as_ref().is_some_and(|plan| plan.version >= 4)),
            optics_v3: recipe.is_some_and(|r| r.optics.as_ref().is_some_and(|plan| plan.version >= 3)),
            convolution: recipe.is_some_and(|r| r.optics.as_ref().is_some_and(|plan| plan.version >= 2)),
            optics: recipe.is_some_and(|r| r.optics.is_some()),
            lut: recipe.is_some_and(|r| r.lut.is_some()),
            colors: recipe.is_some_and(|r| !r.colors.is_empty()),
            tool_defaults: recipe.is_some_and(|r| r.tool.is_some()),
            discrete: recipe.is_some_and(|r| r.sliders.iter().any(|s| !s.kind.is_continuous())),
            sliders: recipe.is_some_and(|r| !r.sliders.is_empty()),
            mask_paint: repair || recipe.is_some_and(|r| r.brushes.is_some()),
            pressure: recipe.and_then(|r| r.brushes.as_ref()).is_some_and(|b| b.uses_pressure()),
        };
        self.check(required)?;
        Ok(required)
    }

    pub(crate) fn check(self, required: Self) -> Result<(), String> {
        if required.field_v1 && !self.field_v1 {
            return Err("This adapter lacks vector fields v1.".into());
        }
        if required.field_v2 && !self.field_v2 {
            return Err("This adapter lacks vector fields v2.".into());
        }
        if required.expanded_program && !self.expanded_program {
            return Err("Use a current adapter for field v12 and expanded controls.".into());
        }
        if required.large_scene && !self.large_scene {
            return Err("Large scenes require EffectLayerV6.".into());
        }
        if required.extended_math && !self.extended_math {
            return Err("This adapter lacks field v11 math.".into());
        }
        if required.field_v3 && !self.field_v3 {
            return Err("This adapter lacks vector fields v3 for geometry, lighting and noise.".into());
        }
        if required.variations && !self.variations {
            return Err("This adapter cannot present named variations.".into());
        }
        if required.second_reference && !self.second_reference {
            return Err("This editor cannot supply two reference layers.".into());
        }
        if required.reference && !self.reference {
            return Err("Choose an editor that supports an explicit second layer.".into());
        }
        if required.uv && !self.uv {
            return Err("This editor cannot supply selected pixel coordinates.".into());
        }
        if required.neighbors && !self.neighbors {
            return Err("This editor cannot supply adjacent frame measurements.".into());
        }
        if required.raster && !self.raster {
            return Err("This adapter cannot supply selected raster inputs.".into());
        }
        if required.offset_samples && !self.offset_samples {
            return Err("This adapter cannot sample offset colors from the selection.".into());
        }
        if required.object_time && !self.object_time {
            return Err("This adapter cannot write animated solid layers.".into());
        }
        if required.frame_signals && !self.frame_signals {
            return Err("This adapter cannot supply Pulse color, tone and shot measurements.".into());
        }
        if required.outputs && !self.outputs {
            return Err("This adapter cannot apply multiple field outputs.".into());
        }
        if required.tool_defaults && !self.tool_defaults {
            return Err("This adapter cannot use the requested native tool defaults.".into());
        }
        if required.discrete && !self.discrete {
            return Err("This editor cannot display discrete controls.".into());
        }
        if required.sliders && !self.sliders {
            return Err("This adapter cannot show package controls.".into());
        }
        if required.colors && !self.colors {
            return Err("This adapter cannot present package color pickers.".into());
        }
        if required.workspace && !self.workspace {
            return Err(
                "Tabs, groups, canvas views and more than 16 controls need a v16 layer, clip or selection editor. For Dialogue use basic controls."
                    .into(),
            );
        }
        if required.long_program && !self.long_program {
            return Err(
                "Programs over 64 blocks require a v16 layer, clip or selection editor. Reduce the program for older hosts or Dialogue.".into()
            );
        }
        if required.panel_tools && !self.panel_tools {
            return Err(
                "Named slider stops, units, nudges and inline choices require a v9 layer, clip or selection panel. Remove them for this adapter."
                    .into(),
            );
        }
        if required.conditional_controls && !self.conditional_controls {
            return Err("This panel requires a v8 adapter with conditional controls.".into());
        }
        if required.layer_contacts && !self.layer_contacts {
            return Err("Disc contacts need the v11 EffectCraft layer adapter. Remove simulation for regular Motion.".into());
        }
        if required.simulation && !self.simulation {
            return Err("Simulated formations need EffectCraft layer adapter v8.".into());
        }
        if required.timing && !self.timing {
            return Err("Timeline edits require the v13 EffectCraft layer adapter.".into());
        }
        if required.motion && !self.motion {
            return Err("Selected-layer motion needs EffectCraft layer adapter v8.".into());
        }
        if required.optics_v7 && !self.optics_v7 {
            return Err("Aperture glow needs a v17 layer, clip or selection adapter. Choose Soft glow on older hosts.".into());
        }
        if required.optics_v6 && !self.optics_v6 {
            return Err("Gradient contours need a v15 layer, clip or selection adapter. Use a plain Outline on earlier hosts.".into());
        }
        if required.optics_v5 && !self.optics_v5 {
            return Err(
                "Lens and grain require a v14 layer, clip or selection adapter. Remove these passes and save as optics v4 for v12 hosts.".into()
            );
        }
        if required.optics_v4 && !self.optics_v4 {
            return Err("Diffusion needs a v12 layer, selection or clip adapter. Use Soft glow on earlier v10 or v11 hosts.".into());
        }
        if required.optics_v3 && !self.optics_v3 {
            return Err(
                "Optics v3 needs a v10 layer, selection or video adapter. Remove line screens and soft glow to target earlier adapters.".into()
            );
        }
        if required.convolution && !self.convolution {
            return Err("Custom optical kernels need a v9 layer, selection or video adapter.".into());
        }
        if required.optics && !self.optics {
            return Err("Spatial optics needs a v7 layer, selection or video adapter.".into());
        }
        if required.lut && !self.lut {
            return Err("This adapter cannot use an embedded Grade table.".into());
        }
        if required.mask_paint && !self.mask_paint {
            return Err("This adapter lacks brush masks.".into());
        }
        if required.pressure && !self.pressure {
            return Err("This pack requires pressure input.".into());
        }
        Ok(())
    }
}

/// UI summary. The private identity also distinguishes identical imports in different sessions.
#[derive(Clone, Debug)]
pub struct Offer {
    pub status: Status,
    pub permission: &'static str,
    pub tool: Option<crate::recipe::ToolDefaults>,
    pub required: Capabilities,
    pub field: Option<crate::recipe::FieldInfo>,
    summary: Option<String>,
    pub settings: Settings,
    pub controls: Vec<crate::Control>,
    pub colors: Vec<crate::ColorControl>,
    pub variations: Vec<crate::VariationChoice>,
    import: Weak<Signals>,
}

impl Offer {
    /// Describe the actual field workload before Enable. A Grade samples a fixed lattice, independently of the target size.
    pub fn field_summary(&self) -> Option<&str> {
        self.summary.as_deref()
    }

    fn describe(settings: Settings, info: crate::recipe::FieldInfo, required: Capabilities) -> String {
        let mut message = format!("Field v{} · {} blocks · {} work units per sample", info.version, info.nodes, info.work_per_sample);
        match settings {
            Settings::Portrait { .. } => {
                let limit = info.max_samples.min(craft_brush_pack::MAX_MASK_PIXELS);
                message.push_str(&format!(" · selection bounds up to {limit} pixels"));
            }
            Settings::Dialogue { .. } if required.outputs => {
                message.push_str(" · camera votes, microphone weights and optional Volume envelope at 100 ms intervals")
            }
            Settings::Pulse { .. } if required.outputs => {
                message.push_str(" · exposure, temperature, tint, saturation, contrast, highlights and shadows")
            }
            Settings::Formation(_) if required.object_time && required.outputs => {
                message.push_str(" · 33 samples of position, tint, size, pitch and roll")
            }
            Settings::Formation(_) if required.object_time => message.push_str(" · 33 samples of 3D position"),
            Settings::Formation(_) if required.outputs => message.push_str(" · position, tint, size, pitch and roll"),
            Settings::Beacon { .. } if required.outputs => message.push_str(" · 65 samples of position, intensity, tint, size, streak and ring"),
            Settings::Grade { .. } if required.optics => message.push_str(" · per-pass controls"),
            Settings::Grade { .. } => message.push_str(" · 4913 RGB samples"),
            _ => {}
        }
        message
    }

    pub fn control_visible(&self, index: usize, values: &[f32]) -> bool {
        crate::Control::visible(&self.controls, index, values)
    }

    /// Invocation values always contain scalars first, then complete RGB triples.
    pub fn defaults(&self) -> Vec<f32> {
        self.controls.iter().map(|c| c.default).chain(self.colors.iter().flat_map(|c| c.default)).collect()
    }

    pub fn edit_srgb(&self, values: &mut [f32], mut show: impl FnMut(&str, &mut [u8; 3]) -> bool) -> bool {
        self.edit_colors(values, |name, channels| crate::ColorControl::edit(channels, |rgb| show(name, rgb)))
    }

    pub fn edit_colors(&self, values: &mut [f32], mut show: impl FnMut(&str, &mut [f32; 3]) -> bool) -> bool {
        if values.len() != self.controls.len() + 3 * self.colors.len() {
            return false;
        }
        let mut changed = false;
        for (control, values) in self.colors.iter().zip(values[self.controls.len()..].as_chunks_mut::<3>().0) {
            changed |= show(&control.label, values);
        }
        changed
    }
}

/// Single-use adoption right. Drop on Cancel. T must identify the document, selection and content revision.
#[derive(Debug)]
pub struct Grant<T> {
    scope: Scope<T>,
    settings: Settings,
}

#[derive(Debug)]
pub(super) struct Scope<T> {
    target: T,
    pub(super) cancellation: Cancellation,
}

#[derive(Default, Debug)]
pub(super) struct Signals {
    revoked: AtomicBool,
    observation: Option<crate::events::GrantEvent>,
    workers: std::sync::Mutex<Vec<Weak<AtomicBool>>>,
}

impl Signals {
    pub(super) fn ensure_live(&self) -> Result<(), &'static str> {
        if self.revoked.load(Ordering::Acquire) {
            return Err("This package was retired. Choose it again for a fresh review.");
        }
        Ok(())
    }

    fn attach(&self, stop: &Arc<AtomicBool>) -> bool {
        let Ok(mut workers) = self.workers.lock() else { return false };
        if self.revoked.load(Ordering::Acquire) {
            return false;
        }
        workers.retain(|w| w.strong_count() != 0);
        if workers.len() >= 16 {
            return false;
        }
        workers.push(Arc::downgrade(stop));
        true
    }

    pub(super) fn revoke(&self) {
        self.end(crate::events::Kind::Cancelled);
    }

    fn end(&self, kind: crate::events::Kind) -> bool {
        if self.revoked.swap(true, Ordering::AcqRel) {
            return false;
        }
        if let Some(event) = &self.observation {
            event.end(kind);
        }
        let mut workers = self.workers.lock().unwrap_or_else(|e| e.into_inner());
        for flag in workers.drain(..).filter_map(|w| w.upgrade()) {
            flag.store(true, Ordering::Release);
        }
        true
    }
}

impl Drop for Signals {
    fn drop(&mut self) {
        self.revoke();
    }
}

/// A worker can observe cancellation and reimport. It cannot authorize an edit.
#[derive(Debug, Clone)]
pub struct Cancellation {
    import: Weak<Signals>,
    grant: Arc<Signals>,
    request: Option<Arc<AtomicBool>>,
}

impl Cancellation {
    /// Link a fresh decoder or render stop flag to this grant and import.
    /// Stopping the child never revokes its parent or a sibling request.
    pub fn for_request(&self, stop: Arc<AtomicBool>) -> Result<Self, String> {
        if self.request.is_some()
            || stop.load(Ordering::Acquire)
            || !self.grant.attach(&stop)
            || !self.import.upgrade().is_some_and(|import| import.attach(&stop))
            || stop.load(Ordering::Acquire)
        {
            stop.store(true, Ordering::Release);
            return Err("Preview cancelled or too many active requests.".into());
        }
        Ok(Self { grant: self.grant.clone(), import: self.import.clone(), request: Some(stop) })
    }

    pub fn cancel(&self) {
        if let Some(flag) = &self.request {
            flag.store(true, Ordering::Release);
        } else {
            self.grant.revoke();
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.grant.revoked.load(Ordering::Acquire)
            || self.import.upgrade().is_none_or(|s| s.revoked.load(Ordering::Acquire))
            || self.request.as_ref().is_some_and(|flag| flag.load(Ordering::Acquire))
    }
}

impl<T> Drop for Scope<T> {
    fn drop(&mut self) {
        self.cancellation.cancel();
    }
}

/// The only optional resources a masked pixel recipe can provide.
pub struct PortraitResources<'a> {
    pub field: Option<&'a craft_field::Field>,
    pub brushes: Option<craft_brush_pack::Pack>,
}

const STALE: &str = "The package or target changed. Review again. Nothing was applied.";

impl Offer {
    /// Reimporting identical bytes still requires a fresh offer and consent.
    pub fn is_current(&self, review: &Review) -> bool {
        review.recognizes(&self.import)
    }
}

impl Review {
    // A retained import may still supply an inert status after source verification fails.
    // Identical bytes on disk cannot revive an invalidated offer.
    pub(super) fn recognizes(&self, identity: &Weak<Signals>) -> bool {
        self.0.as_ref().is_some_and(|i| identity.ptr_eq(&Arc::downgrade(&i.identity)) && i.identity.ensure_live().is_ok())
    }

    /// A file picker may accept more than one explicit native operation.
    pub fn offer_one_of(&self, supported: &[Reference], capabilities: Capabilities) -> Result<Offer, String> {
        self.require_recipe_picker()?;
        let operation = self.operation().ok_or("Choose an editor recipe or a reference package.")?;
        if !supported.contains(&operation) {
            let choices = supported.iter().map(|s| s.name()).collect::<Vec<_>>().join(" or ");
            return Err(format!("This file supplies {}. Choose {choices}.", operation.name()));
        }
        self.offer_with(operation, capabilities)
    }

    /// Negotiate only the operation that this native adapter can perform.
    pub fn offer(&self, supported: Reference) -> Result<Offer, String> {
        self.offer_with(supported, Capabilities::default())
    }

    pub fn offer_with(&self, supported: Reference, capabilities: Capabilities) -> Result<Offer, String> {
        let import = self.0.as_ref().ok_or("Import a package for review first.")?;
        import.identity.ensure_live()?;
        self.require_recipe_picker()?;
        let settings = import.package.settings().ok_or("Glow is available for receipt review only.")?;
        let wanted = settings.operation();
        if wanted != supported {
            return Err(format!("{} needs {}. Choose a {} package.", wanted.name(), wanted.host(), supported.name()));
        }
        let required = capabilities.negotiate(&import.package)?;
        let permission = match (wanted, required.field_v1) {
            (Reference::Portrait, _) if required.second_reference && required.offset_samples => {
                "Read the selection on the target and two chosen reference layers, including target offsets up to 64 pixels per axis. Apply changes only target color."
            }
            (Reference::Portrait, _) if required.second_reference => {
                "Read the selection on the target and two chosen reference layers. Apply changes only target color. Both references and target opacity stay unchanged."
            }
            (Reference::Portrait, _) if required.reference && required.offset_samples => {
                "Read selected target and reference colors, including target offsets up to 64 pixels on each axis. Apply edits target color only. Reference pixels and target opacity stay unchanged."
            }
            (Reference::Portrait, _) if required.reference => {
                "Read target color and the matching selection on one chosen reference layer. Apply edits only selected target color. Reference pixels and target opacity stay unchanged."
            }
            (Reference::Pulse, _) if required.neighbors && required.outputs => {
                "Compare previous, current and next measurements within each shot of the selected clip, up to 360 frames. Apply writes color and exposure keys. Audio stays unchanged."
            }
            (Reference::Pulse, _) if required.neighbors => {
                "Compare previous, current and next measurements within each shot of the selected clip, up to 360 frames. Apply writes exposure keys. Audio stays unchanged."
            }
            (Reference::Portrait, _) if required.offset_samples => {
                "Sample original colors inside the selection up to 64 pixels away on each axis. Apply changes selected color under the brush mask and preserves opacity."
            }
            (Reference::Portrait, _) if required.raster => {
                "Preview selected RGB, local pixel differences and coverage. Apply changes color inside the selection and brush mask. Opacity stays unchanged."
            }
            (Reference::Motion, _) if required.layer_contacts => {
                "Use only the selected 2D layer positions for disc contacts and springs. Preview privately. Apply writes position and opacity on those layers."
            }
            (Reference::Motion, _) if matches!(settings,Settings::Motion(m) if m.text_only) => {
                "Animate only selected text layers. Apply writes position and opacity keys without changing any text."
            }
            (Reference::Formation, _) if required.simulation => {
                "Preview up to 48 moving solids using gravity and sphere contacts. Apply writes 33 native poses, with camera access only if separately chosen."
            }
            (Reference::Formation, _) if required.object_time => {
                "Preview up to 48 moving solids with up to 33 keys per changing property. Camera placement needs a separate choice. Apply can group solids under one 3D null."
            }
            (Reference::Pulse, _) if required.frame_signals && required.outputs => {
                "Measure mean color, tonal range and shot boundaries on up to 360 frames. Apply writes one editable color and exposure effect. Audio stays unchanged."
            }
            (Reference::Pulse, _) if required.frame_signals => {
                "Measure mean color, tonal range and shot boundaries on up to 360 frames. Apply writes exposure keys on this clip. Audio stays unchanged."
            }
            (Reference::Pulse, _) if required.outputs => {
                "Measure up to 360 frames. Apply writes editable exposure, color and tone controls to one Color Grading effect on this clip. Audio stays unchanged."
            }
            (Reference::Grade, _) if required.optics => {
                "Read neighboring pixels inside this target for up to four linear-light passes. Apply changes color only and preserves alpha."
            }
            (Reference::Grade, _) if required.lut => {
                "Preview the embedded 17³ RGB table and color adjustments. Apply changes color on this target only."
            }
            (Reference::Beacon, _) if required.outputs && required.mask_paint => {
                "Preview one layer and paint a holdout. Apply saves one light with animated position, intensity, tint, size, streak and ring plus the painted coverage."
            }
            (Reference::Beacon, _) if required.outputs => {
                "Preview one layer. Apply adds one light with animated position, intensity, tint, size, streak and ring."
            }
            (Reference::Beacon, _) if required.mask_paint => {
                "Preview the selected layer and paint a light holdout. Apply saves one editable light, its motion and the painted coverage."
            }
            (Reference::Beacon, true) => "Preview the selected layer. Apply adds an editable light with animated position and intensity keys.",
            (Reference::Dialogue, _) if required.outputs => {
                "Measure two approved microphone levels for picture cuts or markers. With separate permission, propose Volume keys for one selected audio clip. Apply only the reviewed edit."
            }
            (Reference::Dialogue, true) => {
                "Weight two microphones for picture cuts or use their levels for markers. Volume keys on one selected audio clip require separate permission. Apply only the reviewed edit."
            }
            (Reference::Timing, _) => match settings {
                Settings::Timing(t) => t.mode.permission(),
                _ => return Err("Review the Timing operation again.".into()),
            },
            _ => wanted.permission(),
        };
        let (controls, colors, field, variations, tool) = match &import.package {
            crate::ReviewedPackage::Recipe { recipe, .. } => {
                let controls = recipe.controls()?;
                let colors = recipe.colors()?;
                let variations = recipe.resolve_variations(&controls, &colors)?;
                (controls, colors, recipe.field.as_ref().map(craft_field::Field::info).transpose()?, variations, recipe.tool)
            }
            _ => (Vec::new(), Vec::new(), None, Vec::new(), None),
        };
        let mut summary = field.map(|info| Offer::describe(settings, info, required));
        if let crate::ReviewedPackage::Recipe { recipe, .. } = &import.package
            && let Some(plan) = &recipe.optics
        {
            use craft_field::optics::Pass;
            let names = plan
                .passes
                .iter()
                .map(|pass| match pass {
                    Pass::Kernel { .. } => "3x3 kernel",
                    Pass::Lens { .. } => "Barrel lens",
                    Pass::Grain { .. } => "Seeded grain",
                    Pass::Aperture { .. } => "Aperture glow",
                    Pass::Diffusion { perceptual: true, .. } => "Perceptual diffusion",
                    Pass::Diffusion { .. } => "Linear diffusion",
                    Pass::SoftGlow { .. } => "Soft glow",
                    Pass::Bloom { .. } => "Bloom",
                    Pass::Contour { alpha_edges: true, .. } => "Alpha contour",
                    Pass::Contour { .. } => "Luminance contour",
                    Pass::Outline { .. } => "Outline",
                    Pass::Raster { .. } => "Line screen",
                    Pass::Crt { .. } => "CRT",
                })
                .collect::<Vec<_>>()
                .join(" → ");
            summary = Some(match summary {
                Some(info) => format!("{names} · {info}"),
                None => names,
            });
        }
        if let Some(tool) = tool {
            let text = tool.description();
            summary = Some(match summary {
                Some(field) => format!("{field} · {text}"),
                None => text,
            });
        }
        Ok(Offer {
            tool,
            field,
            summary,
            variations,
            controls,
            colors,
            required,
            status: import.status(),
            permission,
            settings,
            import: Arc::downgrade(&import.identity),
        })
    }

    // Check the container at consent and adoption, never per frame or paint event.
    pub(super) fn verify_source(&self) -> Result<(), String> {
        if self.is_inspection_only() {
            return Err("Plugin access is off in inspection-only mode. Return to normal mode and review the package again.".into());
        }
        let import = self.0.as_ref().ok_or(STALE)?;
        crate::health::check(import.package.receipt_identity().0)?;
        import.identity.ensure_live()?;
        if let Some((path, digest)) = &import.source
            && !crate::read_package(path).is_ok_and(|bytes| crate::package_digest(&bytes) == *digest)
        {
            import.identity.revoke();
            return Err("This package changed or is missing. Refresh the library and review it again.".into());
        }
        Ok(())
    }

    /// Call from explicit consent only. A receipt comparison alone never takes this step.
    pub fn enable<T: PartialEq>(&self, offer: &Offer, target: T) -> Result<Grant<T>, String> {
        self.enable_with(offer, || Ok(target))
    }

    /// Validate consent, import identity and the receipt before resolving native data for this target.
    pub fn enable_with<T: PartialEq>(&self, offer: &Offer, resolve: impl FnOnce() -> Result<T, String>) -> Result<Grant<T>, String> {
        self.authorize(|| {
            let current = self.offer_with(offer.settings.operation(), offer.required)?;
            if !current.import.ptr_eq(&offer.import)
                || current.field != offer.field
                || current.required != offer.required
                || current.status != offer.status
                || current.tool != offer.tool
                || current.settings != offer.settings
                || current.controls != offer.controls
                || current.variations != offer.variations
                || current.colors != offer.colors
                || current.permission != offer.permission
            {
                return Err(STALE.into());
            }
            if matches!(current.status.comparison, Some(ReceiptComparison::Invalid | ReceiptComparison::Mismatch)) {
                return Err("Receipt did not match. Review the file again.".into());
            }
            self.verify_source()?;
            let target = resolve()?;
            Ok(Grant { scope: Scope::new(self, current.import, target), settings: current.settings })
        })
    }

    fn require_recipe_picker(&self) -> Result<(), String> {
        if let Some(crate::ReviewedPackage::Tool { tool, .. }) = self.0.as_ref().map(|i| &i.package) {
            return Err(format!("Open this package in the {} tool.", tool.command.name()));
        }
        if matches!(self.0.as_ref().map(|i| &i.package), Some(crate::ReviewedPackage::Card { .. })) {
            return Err("This package edits template fields. Open the card tool and select a compatible template instance.".into());
        }
        Ok(())
    }
}

impl<T: PartialEq> Scope<T> {
    pub(super) fn new(review: &Review, import: Weak<Signals>, target: T) -> Self {
        let mut signals = Signals::default();
        signals.observation = review.2.granted();
        Self { target, cancellation: Cancellation { import, grant: Arc::new(signals), request: None } }
    }

    pub(super) fn revalidate(&self, review: &Review, current: &T) -> Result<(), String> {
        self.check(review, current)?;
        review.verify_source()?;
        // A worker may cancel during the bounded source read.
        self.check(review, current)
    }

    pub(super) fn finish(&self, review: &Review, current: &T) -> Result<(), String> {
        self.finish_request(review, current, None)
    }

    pub(super) fn finish_request(&self, review: &Review, current: &T, request: Option<&AtomicBool>) -> Result<(), String> {
        self.revalidate(review, current)?;
        // The request may have been cancelled independently while reading the source.
        // Claim it once, then race parent cancellation at the grant boundary.
        if request.is_some_and(|stop| stop.swap(true, Ordering::AcqRel)) {
            return Err("This preview was cancelled. Preview again.".into());
        }
        self.cancellation.grant.end(crate::events::Kind::Consumed).then_some(()).ok_or_else(|| STALE.into())
    }

    pub(super) fn check(&self, review: &Review, current: &T) -> Result<(), String> {
        if self.cancellation.is_cancelled()
            || !review.recognizes(&self.cancellation.import)
            || current != &self.target
            // A host comparison can itself observe a replacement and revoke access.
            || self.cancellation.is_cancelled()
        {
            self.cancellation.cancel();
            return Err(STALE.into());
        }
        Ok(())
    }
}

/// Private computation inputs frozen together under one grant. The editor still checks the target before adoption.
pub struct BoundProgram {
    settings: Settings,
    field: Option<craft_field::Field>,
    lut: Option<crate::recipe::Lut>,
    optics: Option<craft_field::optics::Stack>,
    simulation: Option<crate::recipe::Simulation>,
}

impl BoundProgram {
    pub fn field(&self) -> Option<&craft_field::Field> {
        self.field.as_ref()
    }

    pub fn simulation(&self) -> Option<crate::recipe::Simulation> {
        self.simulation
    }
    pub fn optics(&self) -> Option<&craft_field::optics::Stack> {
        self.optics.as_ref()
    }
    pub fn grade(&self) -> Result<crate::recipe::Grade, String> {
        if self.optics.is_some() {
            return Err("This package needs a spatial renderer.".into());
        }
        self.settings.bake_grade(self.field(), self.lut.as_ref())
    }
}

impl<T: PartialEq> Grant<T> {
    /// Recheck before reading input and when returning a private result. A failed check is terminal.
    pub fn check(&self, review: &Review, current: &T) -> Result<Settings, String> {
        self.scope.check(review, current)?;
        Ok(self.settings)
    }

    pub fn cancel(&self) {
        self.scope.cancellation.cancel();
    }

    pub fn cancellation(&self) -> Cancellation {
        self.scope.cancellation.clone()
    }

    /// Borrow the expression from this import only, after validating the native target.
    pub fn field<'a>(&self, review: &'a Review, current: &T) -> Result<Option<&'a craft_field::Field>, String> {
        self.check(review, current)?;
        Ok(match review.0.as_ref().map(|i| &i.package) {
            Some(crate::ReviewedPackage::Recipe { recipe, .. }) => recipe.field.as_ref(),
            _ => None,
        })
    }

    /// Freeze control values into a private program. No label or register address comes from the UI.
    pub fn field_with(&self, review: &Review, current: &T, values: &[f32]) -> Result<Option<craft_field::Field>, String> {
        self.check(review, current)?;
        match review.0.as_ref().map(|i| &i.package) {
            Some(crate::ReviewedPackage::Recipe { recipe, .. }) => recipe.bind_controls(values),
            _ if values.is_empty() => Ok(None),
            _ => Err("This package has no custom controls.".into()),
        }
    }

    /// Freeze the entire reviewed program, including resources, before sending work to another thread.
    pub fn program(&self, review: &Review, current: &T, values: &[f32], settings: Settings) -> Result<BoundProgram, String> {
        let reviewed = self.check(review, current)?;
        if matches!(reviewed, Settings::Timing(_)) && settings != reviewed {
            return Err("Timing mode, order and frame limits must match the reviewed package.".into());
        }
        if matches!(reviewed,Settings::Motion(m) if !matches!(settings,Settings::Motion(next) if next.text_only==m.text_only && next.fade==m.fade)) {
            return Err("Review the motion targets and affected properties again.".into());
        }
        if reviewed.operation() != settings.operation() {
            return Err("These controls do not match the enabled operation.".into());
        }
        settings.validate()?;
        let field = self.field_with(review, current, values)?;
        if let Settings::Formation(layout) = settings {
            layout.admit_motion(field.as_ref().is_some_and(craft_field::Field::uses_time))?;
        }
        let (lut, optics, simulation) = match review.0.as_ref().map(|i| &i.package) {
            Some(crate::ReviewedPackage::Recipe { recipe, .. }) => (recipe.lut.clone(), recipe.optics.as_ref(), recipe.simulation),
            _ => (None, None, None),
        };
        let optics = match (optics, settings) {
            (Some(plan), Settings::Grade { contrast, saturation, strength }) => Some(plan.bind(field.as_ref(), contrast, saturation, strength)?),
            (Some(_), _) => return Err("Choose a Grade package for optics.".into()),
            (None, _) => None,
        };
        if simulation.is_some()
            && let Settings::Formation(layout) = settings
        {
            layout.admit_motion(true)?;
        }
        Ok(BoundProgram { settings, field, lut, optics, simulation })
    }

    /// Bake only the reviewed grade with the host's current controls.
    pub fn grade(&self, review: &Review, current: &T, values: &[f32], settings: Settings) -> Result<crate::recipe::Grade, String> {
        self.program(review, current, values, settings)?.grade()
    }

    /// Resolve only the reviewed pack. No file reads or host defaults are implicit.
    pub fn brushes(&self, review: &Review, current: &T) -> Result<Option<craft_brush_pack::Pack>, String> {
        if !matches!(self.check(review, current)?, Settings::Portrait { .. } | Settings::Mend { .. } | Settings::Beacon { .. }) {
            return Err("This operation cannot use brush packs.".into());
        }
        let Some(crate::ReviewedPackage::Recipe { recipe, .. }) = review.0.as_ref().map(|i| &i.package) else { return Ok(None) };
        recipe
            .brushes
            .as_ref()
            .map(|b| b.bind(&craft_brush_pack::KNOWN_CAPABILITIES))
            .transpose()
            .map_err(|e| format!("Cannot use brush pack. {e:?}"))
    }

    pub fn portrait<'a>(&self, review: &'a Review, current: &T) -> Result<PortraitResources<'a>, String> {
        if !matches!(self.check(review, current)?, Settings::Portrait { .. } | Settings::Mend { .. }) {
            return Err("Choose a Portrait or Mend package.".into());
        }
        Ok(PortraitResources { field: self.field(review, current)?, brushes: self.brushes(review, current)? })
    }

    /// Consume immediately before native adoption, under the same editor write access as the edit.
    pub fn finish(self, review: &Review, current: &T) -> Result<(), String> {
        self.scope.finish(review, current)
    }
}
