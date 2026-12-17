//! Read-only capability projection of validated operations. A report never confers access.
use crate::{
    Capabilities,
    library::{Descriptor, Host, Target},
    reference::Reference,
    tool::Command,
};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Serialize)]
pub enum Work {
    Metadata,
    Geometry,
    Pixels,
    Frames,
    Audio,
    File,
}

pub(crate) struct Registration {
    name: &'static str,
    pub(crate) hosts: &'static [Host],
    work: Work,
}

impl Command {
    pub(crate) fn registration(&self) -> Registration {
        use Host::*;
        use Work::*;
        let (name, hosts, work): (&str, &'static [Host], Work) = match self {
            Self::Inspect(_) => ("tool.inspect", &[EffectCraft, FilmCraft, PhotoCraft], Metadata),
            Self::Audio(_) => ("tool.audio", &[FilmCraft], Audio),
            Self::Spectrum(_) => ("tool.spectrum", &[FilmCraft], Audio),
            Self::Quiet(_) => ("tool.quiet", &[FilmCraft], Audio),
            Self::CutNotes { .. } => ("tool.cut_notes", &[FilmCraft], Audio),
            Self::ReviewNotes { .. } => ("tool.review_notes", &[FilmCraft], File),
            Self::Restore(_) => ("tool.restore", &[FilmCraft], Frames),
            Self::Finish(_) => ("tool.finish", &[PhotoCraft], Pixels),
            Self::Develop(_) => ("tool.develop", &[PhotoCraft], Pixels),
            Self::Place { .. } => ("tool.place", &[PhotoCraft], File),
            Self::Fusion(_) => ("tool.fusion", &[PhotoCraft], Pixels),
            Self::CurveStack(_) => ("tool.curve_stack", &[PhotoCraft], Pixels),
            Self::Matte(_) => ("tool.matte", &[PhotoCraft], Pixels),
            Self::Pattern(_) => ("tool.pattern", &[PhotoCraft], Pixels),
            Self::Retouch(_) => ("tool.retouch", &[PhotoCraft], Pixels),
            Self::Stroke { .. } => ("tool.stroke", &[PhotoCraft], Pixels),
            Self::Curves(_) => ("tool.curves", &[FilmCraft, PhotoCraft], Pixels),
            Self::Match(_) => ("tool.match", &[FilmCraft, PhotoCraft], Pixels),
            Self::Art { .. } => ("tool.art", &[EffectCraft, PhotoCraft], File),
            Self::Guides(_) => ("tool.guides", &[EffectCraft, PhotoCraft], Geometry),
            Self::Mix(_) => ("tool.mix", &[EffectCraft, PhotoCraft], Pixels),
            Self::Filter(_) => ("tool.filter", &[EffectCraft, PhotoCraft], Pixels),
            Self::Lighting { .. } => ("tool.lighting", &[EffectCraft], Geometry),
            Self::Reveal(_) => ("tool.reveal", &[EffectCraft], Pixels),
            Self::Duplicate { .. } => ("tool.duplicate", &[EffectCraft], Metadata),
            Self::CloneKeys { .. } => ("tool.clone_keys", &[EffectCraft], Metadata),
            Self::Surface(_) => ("tool.surface", &[EffectCraft], Geometry),
            Self::Shake(_) => ("tool.shake", &[EffectCraft], Geometry),
            Self::Emitter(_) => ("tool.emitter", &[EffectCraft], Geometry),
            Self::Rig(_) => ("tool.rig", &[EffectCraft], Geometry),
            Self::Bodies(_) => ("tool.bodies", &[EffectCraft], Geometry),
            Self::Track { .. } => ("tool.track", &[EffectCraft], Frames),
            Self::Beats(_) => ("tool.beats", &[EffectCraft, FilmCraft], Audio),
            Self::Flow(_) => ("tool.flow", &[EffectCraft, FilmCraft], Frames),
            Self::Delivery(_) => ("tool.delivery", &[EffectCraft, FilmCraft], Metadata),
            Self::Wipe(_) => ("tool.wipe", &[EffectCraft, FilmCraft], Frames),
            Self::Picture(_) => ("tool.picture", &[EffectCraft, FilmCraft], File),
            Self::Markers(_) => ("tool.markers", &[EffectCraft, FilmCraft], Audio),
            Self::Captions { .. } => ("tool.captions", &[EffectCraft, FilmCraft], File),
        };
        Registration { name, hosts, work }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Contract {
    required: BTreeMap<&'static str, u16>,
    optional: BTreeMap<&'static str, u16>,
    pub work: Work,
    pub recipe_api: Option<[u16; 2]>,
    /// Editors that can resume the package-specific editing session after fresh review.
    pub saved_schema: Option<(Host, u8)>,
}

impl Contract {
    fn new(name: &'static str, work: Work) -> Self {
        Self { required: BTreeMap::from([(name, 1)]), optional: BTreeMap::new(), work, recipe_api: None, saved_schema: None }
    }
    pub fn required(&self) -> &BTreeMap<&'static str, u16> {
        &self.required
    }
    pub fn optional(&self) -> &BTreeMap<&'static str, u16> {
        &self.optional
    }
    pub(crate) fn card() -> Self {
        Self::new("ui.card", Work::Metadata)
    }
    pub(crate) fn receipt() -> Self {
        Self::new("inspect.receipt", Work::Metadata)
    }
    pub(crate) fn tool(command: &Command) -> Self {
        let reg = command.registration();
        let mut contract = Self::new(reg.name, reg.work);
        use Command::*;
        match command {
            Surface(_) => contract.saved_schema = Some((Host::EffectCraft, 1)),
            Pattern(_) => contract.saved_schema = Some((Host::PhotoCraft, 1)),
            Wipe(_) | Audio(_) => contract.saved_schema = Some((Host::FilmCraft, 1)),
            Finish(f) => {
                contract.required.insert("tool.matte", 1);
                if f.retouch.is_some() {
                    contract.required.insert("tool.retouch", 1);
                }
                if !f.adjustments.is_empty() {
                    contract.required.insert("tool.curves", 1);
                }
            }
            Develop(_) | Match(_) | CurveStack(_) => {
                contract.required.insert("tool.curves", 1);
            }
            CutNotes { .. } => {
                contract.required.insert("tool.quiet", 1);
                contract.required.insert("timeline.markers", 1);
            }
            _ => {}
        }
        contract
    }

    pub(crate) fn recipe(op: Reference, caps: Capabilities, api: Option<[u16; 2]>) -> Self {
        use Reference::*;
        let (name, work) = match op {
            Beacon => ("recipe.beacon", Work::Geometry),
            Formation => ("recipe.formation", Work::Geometry),
            Drift => ("recipe.drift", Work::Geometry),
            Motion => ("recipe.motion", Work::Geometry),
            Timing => ("recipe.timing", Work::Metadata),
            Grade => ("recipe.grade", Work::Pixels),
            Dialogue => ("recipe.dialogue", Work::Audio),
            Pulse => ("recipe.pulse", Work::Frames),
            Portrait => ("recipe.portrait", Work::Pixels),
            Mend => ("recipe.mend", Work::Pixels),
        };
        let mut contract = Self::new(name, work);
        contract.recipe_api = api;
        // Destructure exhaustively so a new negotiated feature cannot vanish from reports.
        macro_rules! project {
            ($($flag:ident => $key:literal, $level:literal;)+) => {
                let Capabilities { $($flag,)+ }=caps;
                $(if $flag {
                    let current=contract.required.entry($key).or_default();
                    *current=(*current).max($level);
                })+
            }
        }
        project! {
            field_v1 => "field.program", 1;
            field_v2 => "field.program", 2;
            field_v3 => "field.program", 3;
            extended_math => "field.math", 1;
            large_scene => "scene.large", 1;
            expanded_program => "field.expanded", 1;
            outputs => "field.outputs", 1;
            raster => "image.raster", 1;
            reference => "image.reference", 1;
            second_reference => "image.reference", 2;
            uv => "image.uv", 1;
            neighbors => "image.neighbors", 1;
            offset_samples => "image.offset", 1;
            frame_signals => "time.meter", 1;
            object_time => "time.object", 1;
            variations => "ui.variations", 1;
            sliders => "ui.sliders", 1;
            discrete => "ui.discrete", 1;
            tool_defaults => "ui.defaults", 1;
            colors => "ui.colors", 1;
            lut => "image.lut", 1;
            optics_v7 => "image.optics", 7;
            optics_v6 => "image.optics", 6;
            optics_v5 => "image.optics", 5;
            optics_v4 => "image.optics", 4;
            optics_v3 => "image.optics", 3;
            convolution => "image.optics", 2;
            optics => "image.optics", 1;
            simulation => "scene.simulation", 1;
            layer_contacts => "scene.contacts", 1;
            panel_tools => "ui.tools", 1;
            workspace => "ui.workspace", 1;
            long_program => "field.long", 1;
            conditional_controls => "ui.conditions", 1;
            timing => "time.timing", 1;
            motion => "time.motion", 1;
            mask_paint => "image.mask_paint", 1;
            pressure => "input.pressure", 1;
        }
        if caps.optics {
            contract.optional.insert("gpu.preview", 1);
        }
        contract
    }
    pub fn summary(&self) -> String {
        let mut parts: Vec<_> = self.required.iter().map(|(name, v)| format!("{name} ≥{v}")).collect();
        for (name, v) in &self.optional {
            parts.push(format!("{name} ≥{v} optional (CPU fallback)"));
        }
        if let Some((host, version)) = self.saved_schema {
            parts.push(format!("{host:?} edit state v{version}"));
        }
        parts.push(format!("{:?} work", self.work));
        parts.join(" · ")
    }
}

impl Descriptor {
    pub(crate) fn target(&self, host: Host) -> Result<&Target, String> {
        let target = self.targets.iter().find(|t| t.host == host).ok_or_else(|| {
            if self.contract.required.contains_key("inspect.receipt") {
                self.detail.clone()
            } else {
                format!("{} does not have a handler in {host:?}.", self.operation)
            }
        })?;
        if let Some(reason) = &target.refusal {
            return Err(reason.clone());
        }
        Ok(target)
    }
    /// Additional ceilings only. Neither unsupported operations nor missing handlers
    /// can be made available by entering a higher number.
    pub fn compatibility(&self, host: Host, limits: &BTreeMap<String, u16>) -> Result<Vec<String>, String> {
        self.target(host)?;
        for (&name, &required) in &self.contract.required {
            if let Some(&max) = limits.get(name)
                && max < required
            {
                return Err(format!("{host:?} needs {name} v{required}. The selected limit is {max}. Update the editor or simplify this entry."));
            }
        }
        Ok(self
            .contract
            .optional
            .iter()
            .filter_map(|(&name, &version)| {
                limits.get(name).is_some_and(|&max| max < version).then(|| format!("{name} v{version} unavailable. Use the CPU preview."))
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Review, tool::Tool};

    fn inspect(bytes: &[u8]) -> Descriptor {
        let mut review = Review::default();
        review.import(bytes).unwrap();
        review.descriptor().unwrap()
    }

    #[test]
    fn author_release_is_independent_of_edit_state_and_host_support() {
        let mut tool = Tool::read(include_bytes!("../../../examples/tools/MintIslands.json")).unwrap();
        tool.id = "org.example.custom-texture".into();
        tool.version = [12, 34, 56];
        let d = inspect(&tool.pack().unwrap());
        assert_eq!(d.status.version, [12, 34, 56]);
        assert_eq!(d.contract.saved_schema, Some((Host::PhotoCraft, 1)));
        assert_eq!(d.contract.required()["tool.pattern"], 1);
        assert!(d.compatibility(Host::EffectCraft, &BTreeMap::from([("tool.pattern".into(), 65535)])).is_err());
        assert!(!d.status.enabled);
    }

    #[test]
    fn ordered_finish_derives_minima_from_steps() {
        let mut tool = Tool::read(include_bytes!("../../../examples/tools/SoftProof.json")).unwrap();
        let limits = BTreeMap::from([("tool.retouch".into(), 0)]);
        let d = inspect(&tool.pack().unwrap());
        assert!(d.compatibility(Host::PhotoCraft, &limits).unwrap_err().contains("tool.retouch"));
        let Command::Finish(f) = &mut tool.command else { panic!() };
        f.retouch = None;
        let d = inspect(&tool.pack().unwrap());
        assert!(d.compatibility(Host::PhotoCraft, &limits).is_ok());
        assert!(d.contract.required().contains_key("tool.curves"));
        assert!(d.contract.required().contains_key("tool.matte"));
    }

    #[test]
    fn optional_acceleration_does_not_weaken_optical_requirements() {
        let d = inspect(include_bytes!("../../../examples/recipes/Aureole.craftplugin"));
        let mut limits = BTreeMap::from([("gpu.preview".into(), 0)]);
        assert_eq!(d.compatibility(Host::EffectCraft, &limits).unwrap().len(), 1);
        limits.insert("image.optics".into(), d.contract.required()["image.optics"] - 1);
        assert!(d.compatibility(Host::EffectCraft, &limits).unwrap_err().contains("image.optics"));
    }

    #[test]
    fn annotated_cut_is_not_an_implicit_upgrade_of_quiet() {
        let d = inspect(include_bytes!("../../../examples/tools/JoinNotes.craftplugin"));
        assert!(d.compatibility(Host::FilmCraft, &BTreeMap::from([("timeline.markers".into(), 0)])).is_err());
        let simple = inspect(include_bytes!("../../../examples/tools/SilenceLift.craftplugin"));
        assert!(!simple.contract.required().contains_key("timeline.markers"));
        let mut tool = Tool::read(include_bytes!("../../../examples/tools/JoinNotes.json")).unwrap();
        let Command::CutNotes { prefix, .. } = &mut tool.command else { panic!() };
        *prefix = "One\nTwo".into();
        assert!(tool.pack().is_err());
    }
}
