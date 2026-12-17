//! A native tool has one typed operation. Parameters can never name files or choose document objects.
use crate::{
    Cancellation, Review, ReviewedPackage, Status, carrier,
    glow::ReceiptComparison,
    invocation::{Scope, Signals},
    library::{Host, Route, Target},
    picture::Picture,
};
use craft_field::{audio, bodies, cues, frames, matte, rig};
use serde::{Deserialize, Serialize};
use std::sync::{
    Arc, Mutex, Weak,
    atomic::{AtomicBool, Ordering},
};

pub const SCHEMA_ID: &str = "craft.tool.1";
pub const MAX_BYTES: usize = 16384;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tool {
    pub schema: String,
    pub id: String,
    pub version: [u32; 3],
    pub title: String,
    pub command: Command,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub enum Command {
    Audio(audio::Chain),
    Lighting { key: f32, fill: f32, rim: f32, tint: [f32; 3], gloss: f32 },
    Match(craft_field::matching::Transfer),
    Reveal(craft_field::reveal::Reveal),
    Spectrum(craft_field::spectrum::Spectrum),
    Develop(crate::develop::Develop),
    Finish(crate::finish::Finish),
    CloneKeys { offset_frames: i32 },
    Duplicate { depth: u8 },
    Place { fit: bool },
    ReviewNotes { export: bool },
    Fusion(craft_field::fusion::Fusion),
    Beats(craft_field::beats::Beats),
    Filter(craft_field::filters::Filter),
    Flow(craft_field::flow::Flow),
    Curves(craft_field::adjust::Curves),
    CurveStack(Vec<craft_field::adjust::Curves>),
    Delivery(crate::delivery::Delivery),
    Guides(craft_field::guides::Guides),
    Mix(craft_field::mix::Mix),
    Shake(craft_field::shake::Shake),
    Quiet(craft_field::quiet::Quiet),
    CutNotes { quiet: craft_field::quiet::Quiet, prefix: String },
    Emitter(craft_field::emitter::Emitter),
    Matte(matte::Matte),
    Retouch(craft_field::retouch::Retouch),
    Stroke { brush: crate::brush::BrushSpec, style: crate::brush::strokes::StrokeStyle },
    Surface(craft_field::surfaces::Surface),
    TileMotion(craft_field::pattern::Motion),
    Pattern(craft_field::pattern::Pattern),
    Rig(rig::Rig),
    Bodies(bodies::Settings),
    Wipe(frames::Wipe),
    Inspect(crate::inspection::Rules),
    RemoveMarker { prefix: String },
    RemoveEmptyLayer { prefix: String },
    Restore(frames::Restore),
    Picture(Picture),
    Markers(cues::OnsetControls),
    Captions { max_lines: u16, offset_ms: i32 },
    Art { fit: bool },
    Track { radius: u8, stabilize: bool },
}

impl Tool {
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_BYTES {
            return Err("A tool declaration can contain at most 16 KiB.".into());
        }
        let tool: Self = serde_json::from_slice(bytes).map_err(|e| format!("Invalid tool. {e}"))?;
        tool.validate()?;
        Ok(tool)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema != SCHEMA_ID {
            return Err("This editor supports craft.tool.1.".into());
        }
        crate::card::validate_identity(&self.id, &self.title)?;
        self.command.validate()
    }

    pub fn pack(&self) -> Result<Vec<u8>, String> {
        self.validate()?;
        let data = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        if data.len() > MAX_BYTES {
            return Err("Reduce this tool to 16 KiB.".into());
        }
        Ok(carrier::wrap(&data))
    }
}

impl Command {
    pub fn validate(&self) -> Result<(), String> {
        match self {
            Self::Delivery(d) => d.validate(),
            Self::Guides(g) => g.validate(),
            Self::Mix(m) => m.validate(),
            Self::Reveal(r) => r.validate(),
            Self::Match(t) => t.validate(),
            Self::Lighting { key, fill, rim, tint, gloss } => {
                let lights = [*key, *fill, *rim];
                if !lights.iter().all(|v| (0.0..=300.0).contains(v)) || !lights.iter().any(|v| *v > 0.) {
                    Err("Use three light levels between 0 and 300 with at least one light on.")
                } else if !tint.iter().all(|v| (0.0..=1.0).contains(v)) || !(0.0..=100.0).contains(gloss) {
                    Err("Use an RGB tint in the unit range and gloss from 0 to 100.")
                } else {
                    Ok(())
                }
            }
            Self::Finish(plan) => plan.validate(),
            Self::Develop(d) => d.validate(),
            Self::Spectrum(s) => s.validate(),
            Self::Duplicate { depth } if !(1..=16).contains(depth) => Err("Choose a copy depth of 1 to 16 levels."),
            Self::CloneKeys { offset_frames } if !(1..=3600).contains(&offset_frames.unsigned_abs()) => {
                Err("Choose a nonzero key offset within 3600 frames.")
            }
            Self::Duplicate { .. } | Self::CloneKeys { .. } => Ok(()),
            Self::Place { .. } | Self::ReviewNotes { .. } => Ok(()),
            Self::Fusion(settings) => settings.validate(),
            Self::Beats(b) => b.validate(),
            Self::Filter(f) => f.validate(),
            Self::Flow(f) => f.validate(),
            Self::Curves(c) => c.validate(),
            Self::CurveStack(rows) => {
                if !(1..=4).contains(&rows.len()) {
                    Err("Choose one to four curve adjustments.")
                } else {
                    rows.iter().try_for_each(craft_field::adjust::Curves::validate)
                }
            }
            Self::Shake(s) => s.validate(),
            Self::CutNotes { prefix, .. } if prefix.trim().is_empty() || prefix.chars().count() > 32 || prefix.chars().any(char::is_control) => {
                Err("Choose a nonblank marker prefix of up to 32 printable characters.")
            }
            Self::Quiet(q) | Self::CutNotes { quiet: q, .. } => q.validate(),
            Self::Emitter(e) => e.validate(),
            Self::Audio(chain) => chain.validate_for(audio::Format::new(48_000, 2)?),
            Self::Matte(m) => m.validate(),
            Self::Retouch(r) => r.validate(),
            Self::Stroke { brush, style } => {
                crate::brush::PackFile::new("Stroke", vec![brush.clone()]).map_err(|_| "Invalid round brush.")?;
                style.validate()
            }
            Self::Surface(s) => s.validate(),
            Self::TileMotion(m) => m.validate(),
            Self::Pattern(p) => p.validate(),
            Self::Rig(r) => r.validate(),
            Self::Bodies(b) => b.validate(),
            Self::Wipe(w) => w.validate().map_err(|_| "Check the sweep angle and softness."),
            Self::Inspect(rules) => rules.validate(),
            Self::RemoveMarker { prefix } | Self::RemoveEmptyLayer { prefix } => {
                if prefix.trim().is_empty() || prefix.chars().count() > 32 || prefix.chars().any(char::is_control) {
                    Err("Choose a nonblank literal prefix of up to 32 printable characters.")
                } else {
                    Ok(())
                }
            }
            Self::Restore(r) => r.validate().map_err(|_| "Check the excursion and agreement thresholds."),
            Self::Picture(p) => return p.validate(),
            Self::Markers(m) => cues::Onsets::new(48_000, *m).map(|_| ()).map_err(|_| "Check the transient threshold and interval."),
            Self::Captions { max_lines, offset_ms } if !(1..=512).contains(max_lines) || offset_ms.unsigned_abs() > 60_000 => {
                Err("Use 1–512 caption entries and at most 60 seconds of offset.")
            }
            Self::Track { radius, .. } if !(1..=16).contains(radius) => Err("Use a search radius of 1–16 pixels."),
            Self::Art { .. } | Self::Track { .. } | Self::Captions { .. } => Ok(()),
        }
        .map_err(str::to_owned)
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::Delivery(_) => "Delivery settings",
            Self::Guides(_) => "Layout guides",
            Self::Mix(_) => "Layer blend",
            Self::Reveal(_) => "Connected reveal",
            Self::Match(_) => "Reference color match",
            Self::Lighting { .. } => "Three-point lighting",
            Self::Duplicate { .. } => "Duplicate composition tree",
            Self::CloneKeys { .. } => "Copy animation keys",
            Self::Finish(_) => "Masked finishing stack",
            Self::Develop(_) => "Channel adjustments",
            Self::Spectrum(_) => "Spectral cleanup",
            Self::Place { .. } => "Place artwork",
            Self::ReviewNotes { export: true } => "Export review comments",
            Self::ReviewNotes { export: false } => "Import review comments",
            Self::Fusion(_) => "HDR exposure merge",
            Self::Beats(_) => "Beat grid",
            Self::Filter(craft_field::filters::Filter::ChromaKey { .. }) => "Chroma key",
            Self::Filter(craft_field::filters::Filter::PixelSort { .. }) => "Pixel sort",
            Self::Curves(_) => "RGB curves",
            Self::CurveStack(_) => "Masked curve stack",
            Self::Flow(_) => "Pixel motion",
            Self::Shake(_) => "Handheld motion",
            Self::Quiet(_) => "Quiet edits",
            Self::CutNotes { .. } => "Annotated cuts",
            Self::Emitter(_) => "Particle emitter",
            Self::Audio(_) => "Audio Chain",
            Self::Matte(_) => "Luminosity Mask",
            Self::Retouch(_) => "Tone and texture",
            Self::Stroke { .. } => "Pressure brush",
            Self::Surface(_) => "Parametric surface",
            Self::TileMotion(_) => "Looping texture",
            Self::Pattern(_) => "Seamless pattern",
            Self::Rig(_) => "Two-bone rig",
            Self::Bodies(_) => "Rigid bodies",
            Self::Wipe(_) => "Wipe",
            Self::Inspect(_) => "Inspect layout",
            Self::RemoveMarker { .. } => "Remove one draft marker",
            Self::RemoveEmptyLayer { .. } => "Remove one empty layer",
            Self::Restore(_) => "Temporal repair",
            Self::Picture(_) => "QOI snapshot",
            Self::Markers(_) => "Transient markers",
            Self::Captions { .. } => "Caption cues",
            Self::Art { .. } => "Vector paths",
            Self::Track { .. } => "Regional tracking",
        }
    }

    pub fn permission(&self) -> &'static str {
        match self {
            Self::CutNotes { .. } => {
                "Read approved audio, trim linked ranges, remap approved captions, shift individually approved markers and add approved join comments."
            }
            Self::Quiet(_) => "Read approved audio, trim linked ranges and remap only approved caption tracks.",
            Self::Emitter(_) => "Sample the approved emission source and bake a particle layer.",
            Self::Audio(_) => "Read one audio clip and add a processing chain, replacing its existing Audio Chain if present.",
            Self::Retouch(_) => "Read selected pixels and create a separate retouched layer with editable coverage.",
            Self::Stroke { .. } => "Use approved pen strokes within the selection to edit the target mask.",
            Self::Delivery(_) => "Prepare local output settings. You choose the destination and start the render separately.",
            Self::Beats(_) => "Analyze approved audio and insert the reviewed beat grid as editable markers.",
            Self::Place { .. } => "Read one image you choose and place it on a new editable layer.",
            Self::ReviewNotes { export: true } => "Read sequence comments inside the approved range and write one new local review file.",
            Self::ReviewNotes { export: false } => "Read one chosen review file and add approved comment markers in the selected range.",
            Self::Fusion(_) => "Read three approved exposure layers, hide the originals and insert a merged float layer.",
            Self::Duplicate { .. } => "Review a composition and its dependencies. Create new compositions with shared media.",
            Self::CloneKeys { .. } => "Copy selected keys onto the same properties at a reviewed frame offset.",
            Self::Finish(_) => "Read selected pixels. Add masked correction or Curves layers above the source in one edit.",
            Self::Develop(_) => "Combine two approved alpha channels, save new coverage and add masked curve adjustments.",
            Self::Spectrum(_) => "Process the approved audio range and keep the reviewed spectral cleanup on the clip.",
            Self::Reveal(_) => "Read one approved source and its static masks. Add an animated reveal.",
            Self::Match(_) => "Measure two approved sources. Add editable RGB curves only to the target.",
            Self::Lighting { .. } => "Inspect one approved object, adjust its material and add three native lights.",
            Self::Mix(_) => "Read two approved layers. Apply changes their blend or replaces their visibility with one blended layer.",
            Self::Curves(_) => "Review an approved image area or clip and add one editable native curve adjustment.",
            Self::CurveStack(_) => "Use selection coverage to mask one to four editable curve layers. The editor previews the resulting composite.",
            Self::Filter(_) => "Read approved pixels and apply a key or sort filter to the reviewed target.",
            Self::Flow(_) => "Read adjacent frames within the approved shot and apply interpolated motion or blur.",
            Self::Guides(_) => "Read the approved bounds and add layout guides.",
            Self::Shake(_) => "Bake motion keys on the approved target. Review any change to composition blur separately.",
            Self::Matte(m) if m.operation == matte::Operation::CreateChannel => "Read approved coverage and create a named alpha channel.",
            Self::Matte(m) if m.operation == matte::Operation::LoadSelection => "Read approved coverage and replace the current selection.",
            Self::Matte(_) => "Read approved coverage and edit one mask or channel.",
            Self::TileMotion(_) => {
                "Apply a looping texture to one approved EffectCraft solid or create one FilmCraft bin item at the active sequence size and rate. No file output."
            }
            Self::Pattern(_) => "Create or regenerate a tile layer and four material channels. Re-edit checks the saved output.",
            Self::Surface(_) => "Create a native 3D mesh or regenerate approved, unmodified geometry in the composition.",
            Self::Rig(_) => "Sample approved controller transforms and bake rotations on two bones.",
            Self::Bodies(_) => "Read selected shapes and bake their positions and rotations.",
            Self::Wipe(_) => "Read both approved sources and apply one transition.",
            Self::RemoveMarker { .. } => {
                "Inspect marker labels, timing and dependencies. Remove only the single matching point marker you choose and confirm."
            }
            Self::RemoveEmptyLayer { .. } => {
                "List eligible unselected raster layers and check content, locks and references. Remove one confirmed empty layer and keep the selected layer."
            }
            Self::Inspect(_) => "Read item count, names, visibility, locks and canvas dimensions on one approved target. Show a private report only.",
            Self::Restore(_) => "Read adjacent frames within the shot and apply one repair.",
            Self::Picture(_) => "Write one reviewed image to a new local file you choose.",
            Self::Markers(_) => "Read approved audio and add transient markers.",
            Self::Captions { .. } => "Read one chosen subtitle file and insert editable caption items.",
            Self::Art { .. } => "Transfer explicitly selected paths with separate approval at the destination.",
            Self::Track { .. } => "Bake a corrected track from approved frames or a chosen track file. Export needs separate approval.",
        }
    }

    pub(crate) fn targets(&self) -> Vec<Target> {
        use Host::*;
        self.registration().hosts
            .iter()
            .map(|&host| {
                let (menu, selection) = match self {
                    Self::RemoveMarker { .. } if host == FilmCraft => ("Clip → Inspect Sequence…", "Choose one matching point comment in the active sequence."),
                    Self::RemoveMarker { .. } => ("Effect → Plugin Package…", "Choose one matching point marker in the active composition."),
                    Self::RemoveEmptyLayer { .. } => ("Filter → Plugins → Plugin Package…", "Select one layer to keep. Choose a different matching empty raster in the review."),
                    Self::Inspect(_) if host == FilmCraft => ("Clip → Inspect Sequence…", "Open one sequence to review its layout."),
                    Self::Inspect(_) if host == PhotoCraft => ("Filter → Plugins → Plugin Package…", "Open one document to review its layers."),
                    Self::Inspect(_) => ("Effect → Plugin Package…", "Open one composition to review its layers."),
                    Self::ReviewNotes { export:true } => ("Clip → Captions and Markers…", "Choose the sequence range and a new local review sheet for its comments."),
                    Self::ReviewNotes { export:false } => ("Clip → Captions and Markers…", "Choose the sequence range and a local review sheet. Existing markers are protected."),
                    Self::Fusion(_) => ("Filter → Plugins → Plugin Package…", "Activate the top of three adjacent linear sRGB float exposures. Deselect before merging."),
                    Self::Place { .. } => ("Filter → Plugins → Plugin Package…", "Open an 8-bit sRGB canvas. Choose one local PNG separately."),
                    Self::Lighting {..} => ("Effect → Plugin Package…","Select an isolated native 3D primitive or embedded mesh."),
                    Self::Reveal(_) => ("Effect → Plugin Package…","Select a solid or PNG still with static masks. Start each seed on visible coverage."),
                    Self::Match(_) if host == FilmCraft => ("Clip → Curve Adjustment…","Choose two distinct SDR frames. Review the target clip before applying curves."),
                    Self::Match(_) => ("Filter → Plugins → Plugin Package…","Choose a reference and target layer in an 8-bit sRGB document."),
                    Self::Duplicate { .. } => ("Effect → Plugin Package…", "Activate a composition. Review its nested copies and the footage they will share."),
                    Self::CloneKeys { .. } => ("Effect → Plugin Package…", "Select layers and keys on the timeline. Leave room for the copies on their properties."),
                    Self::Spectrum(_) => ("Clip → Audio Chain…", "Select one sample-aligned mono or stereo clip up to ten seconds long at the sequence rate."),
                    Self::Finish(_) => ("Filter → Plugins → Plugin Package…","Select pixels on one unmasked 8-bit sRGB layer. Review the mask and each new layer."),
                    Self::Develop(_) => ("Filter → Plugins → Plugin Package…", "Choose two saved alpha channels in an 8-bit sRGB document and a new channel name."),
                    Self::Quiet(_) | Self::CutNotes { .. } => ("Clip → Shorten Pauses…", "Select one linked picture and audio pair."),
                    Self::Emitter(_) => ("Effect → Plugin Package…", "Choose a composition. Mask emitters require one closed manual mask."),
                    Self::Art { .. } if host == EffectCraft => {
                        ("Effect → Plugin Package…", "Select one unlocked 2D layer to export or append editable masks.")
                    }
                    Self::Audio(_) => ("Clip → Audio Chain…", "One file-backed audio clip at normal speed."),
                    Self::Stroke { .. } => ("Filter → Plugins → Plugin Package…", "Make a pixel selection and choose an editable raster mask."),
                    Self::TileMotion(_) if host == FilmCraft => ("Clip → Generate Loop…", "Open a sequence and select a destination bin for the generated item."),
                    Self::TileMotion(_) => ("Effect → Plugin Package…", "Select a single full-size solid in the active composition."),
                    Self::Pattern(_) => ("Filter → Plugins → Plugin Package…", "Open an editable RGB document and choose tile dimensions."),
                    Self::Mix(_) if host == EffectCraft => {
                        ("Effect → Plugin Package…", "Select two isolated full-frame solids in a 32 bpc linear sRGB composition.")
                    }
                    Self::Mix(_) => {
                        ("Filter → Plugins → Plugin Package…", "Activate the upper of two adjacent full-canvas RGB layers. Apply hides both inputs.")
                    }
                    Self::CurveStack(_) | Self::Curves(_) | Self::Filter(_) if host == PhotoCraft => {
                        ("Filter → Plugins → Plugin Package…", "Select pixels on an unlocked top-level 8-bit sRGB layer.")
                    }
                    Self::Curves(_) => ("Clip → Curve Adjustment…", "Select one visible movie or still without a transition or existing grade. A selected shape mask will be copied."),
                    Self::Filter(_) => ("Effect → Plugin Package…", "Select one unlocked visible 2D layer with square pixels. Adjustment layers are unavailable."),
                    Self::Flow(_) if host == EffectCraft => ("Effect → Plugin Package…", "Select one progressive sRGB movie. Set the playhead and work area end for a bake of up to 24 frames."),
                    Self::Beats(_) if host == EffectCraft => ("Effect → Plugin Package…", "Position the playhead and approve one PCM16 WAV file."),
                    Self::Beats(_) => ("Clip → Captions and Markers…", "Select one online audio clip and review its proposed sequence markers."),
                    Self::Flow(_) if host == FilmCraft => {
                        ("Clip → Temporal Repair…", "Select one online movie without transitions. Approve the current and following frames.")
                    }
                    Self::Restore(_) => ("Clip → Temporal Repair…", "Choose a file-backed shot and review its neighboring frames."),
                    Self::Matte(m) if m.operation == matte::Operation::CreateChannel => {
                        ("Filter → Plugins → Plugin Package…", "Choose a new alpha channel name and polarity.")
                    }
                    Self::Guides(_) if host == PhotoCraft => ("Filter → Plugins → Plugin Package…", "Choose the canvas or current selection bounds."),
                    Self::Guides(_) => ("Effect → Plugin Package…", "Open a composition and review the additional guide positions."),
                    Self::Shake(_) => ("Effect → Plugin Package…", "Select one precomposition. Any shutter changes need separate approval."),
                    Self::Surface(_) => ("Effect → Plugin Package…", "Choose a square-pixel composition for the mesh."),
                    Self::Delivery(_) if host == FilmCraft => {
                        ("File → Export → Delivery Settings…", "Choose an active sequence and review the frame range.")
                    }
                    Self::Delivery(_) => ("Effect → Plugin Package…", "Choose a managed Rec. 709 composition. The new queue item starts unchecked."),
                    Self::Wipe(_) if host == EffectCraft => {
                        ("Effect → Plugin Package…", "Select two full-frame opaque solids or two distinct opaque files with at least three overlapping frames. Approve each file separately.")
                    }
                    Self::Matte(_) => ("Filter → Plugins → Plugin Package…", "Select a supported raster and an editable destination."),
                    Self::Rig(_) => ("Effect → Plugin Package…", "Select the two bones and their controllers in order."),
                    Self::Bodies(_) => ("Effect → Plugin Package…", "Select unlocked planar bodies in joint order."),
                    Self::Captions { .. } | Self::Markers(_) if host == FilmCraft => {
                        ("Clip → Captions and Markers…", "Select a timeline and approve the cue source.")
                    }
                    Self::Art { .. } if host == PhotoCraft => {
                        ("Filter → Plugins → Plugin Package…", "Select a work or saved path to export, or place paths in the current RGB document.")
                    }
                    Self::Wipe(_) if host == FilmCraft => ("Clip → Package Wipe…", "Choose two adjacent clips. Set at least three frames and check the source handles for your cut alignment."),
                    Self::Picture(p) if host == FilmCraft && p.profile == crate::picture::Profile::Srgb => {
                        ("File → Export → QOI Snapshot…", "Pause the sequence at a frame and choose a new local .qoi file.")
                    }
                    Self::Track { .. } => {
                        ("Effect → Plugin Package…", "Select an eligible layer and approve a region, four features and a time range.")
                    }
                    Self::Retouch(_) => ("Filter → Plugins → Plugin Package…", "Select pixels in an RGB8 layer and paint the coverage to repair."),
                    Self::Picture(_) if host == EffectCraft => {
                        ("Effect → Plugin Package…", "Open a square-pixel composition and choose a new QOI file.")
                    }
                    Self::Captions { .. } | Self::Markers(_) => {
                        ("Effect → Plugin Package…", "Position the playhead and choose an SRT or PCM16 WAV file.")
                    }
                    _ => ("", ""),
                };
                Target {
                    host,
                    route: match (host, self) {
                        (FilmCraft, Self::Inspect(_) | Self::RemoveMarker { .. }) => Route::Inspection,
                        (FilmCraft, Self::TileMotion(_)) => Route::Generator,
                        (FilmCraft, Self::Delivery(_)) => Route::Delivery,
                        (FilmCraft, Self::Audio(_) | Self::Spectrum(_)) => Route::Audio,
                        (FilmCraft, Self::Quiet(_) | Self::CutNotes { .. }) => Route::Pauses,
                        (FilmCraft, Self::Wipe(_)) => Route::Transition,
                        (FilmCraft, Self::Curves(_) | Self::Match(_)) => Route::Curves,
                        (FilmCraft, Self::Restore(_) | Self::Flow(_)) => Route::Repair,
                        (FilmCraft, Self::Picture(_)) => Route::Snapshot,
                        (FilmCraft, Self::ReviewNotes { .. } | Self::Beats(_) | Self::Markers(_) | Self::Captions { .. }) => Route::Cues,
                        _ => Route::Tool,
                    },
                    menu: menu.into(),
                    selection: selection.into(),
                    refusal: menu.is_empty().then(|| format!("The {} handler is not available in this editor revision.", self.name())),
                }
            })
            .collect()
    }
}

#[derive(Debug, Clone)]
pub struct ToolOffer {
    pub status: Status,
    pub tool: Tool,
    host: Host,
    import: Weak<Signals>,
}

#[derive(Debug)]
pub struct ToolGrant<T> {
    scope: Scope<T>,
    latest: Mutex<Weak<AtomicBool>>,
}

#[derive(Debug)]
pub struct Ticket(Cancellation, Arc<AtomicBool>);

impl Ticket {
    pub fn cancellation(&self) -> Cancellation {
        self.0.clone()
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.is_cancelled()
    }
}

impl ToolOffer {
    /// Reimporting identical bytes still requires a fresh offer and consent.
    pub fn is_current(&self, review: &Review) -> bool {
        review.0.as_ref().is_some_and(|i| self.import.ptr_eq(&Arc::downgrade(&i.identity)))
    }
}

impl Review {
    pub fn tool_offer(&self, host: Host) -> Result<ToolOffer, String> {
        let import = self.0.as_ref().ok_or("Choose a tool first.")?;
        let ReviewedPackage::Tool { tool, .. } = &import.package else { return Err("Choose a native tool package.".into()) };
        let target = tool
            .command
            .targets()
            .into_iter()
            .find(|t| t.host == host)
            .ok_or_else(|| format!("{} is unavailable in {host:?}.", tool.command.name()))?;
        if let Some(reason) = target.refusal {
            return Err(reason);
        }
        Ok(ToolOffer { status: import.status(), tool: tool.as_ref().clone(), host, import: Arc::downgrade(&import.identity) })
    }

    pub fn enable_tool<T: PartialEq>(&self, offer: &ToolOffer, target: T) -> Result<ToolGrant<T>, String> {
        self.authorize(|| {
            let fresh = self.tool_offer(offer.host)?;
            if !fresh.import.ptr_eq(&offer.import)
                || fresh.status != offer.status
                || fresh.tool != offer.tool
                || matches!(fresh.status.comparison, Some(ReceiptComparison::Mismatch | ReceiptComparison::Invalid))
            {
                return Err("The reviewed tool or receipt changed. Review it again.".into());
            }
            self.verify_source()?;
            Ok(ToolGrant { scope: Scope::new(self, fresh.import, target), latest: Mutex::default() })
        })
    }
}

impl<T: PartialEq> ToolGrant<T> {
    pub fn check(&self, review: &Review, current: &T) -> Result<(), String> {
        self.scope.check(review, current)
    }
    pub fn cancellation(&self) -> Cancellation {
        self.scope.cancellation.clone()
    }
    pub fn cancel(&self) {
        self.scope.cancellation.cancel()
    }

    /// Recheck the package file and target at a separate host-authorized file operation.
    /// Never call on repaint. This does not authorize a file or consume the document edit.
    pub fn revalidate(&self, review: &Review, current: &T) -> Result<(), String> {
        self.scope.revalidate(review, current)
    }

    /// Begin before staging. Failure or replacement leaves no earlier ticket current.
    pub fn begin(&self, review: &Review, current: &T) -> Result<Ticket, String> {
        let mut latest = self.latest.lock().map_err(|_| "Interrupted tool review.")?;
        if let Some(old) = latest.upgrade() {
            old.store(true, Ordering::Release);
        }
        self.check(review, current)?;
        let stop = Arc::new(AtomicBool::new(false));
        let linked = self.scope.cancellation.for_request(stop.clone())?;
        *latest = Arc::downgrade(&stop);
        Ok(Ticket(linked, stop))
    }

    pub fn finish(self, review: &Review, current: &T, ticket: &Ticket) -> Result<(), String> {
        if ticket.is_cancelled() || !self.latest.lock().map_err(|_| "Interrupted tool review.")?.ptr_eq(&Arc::downgrade(&ticket.1)) {
            return Err("Preview the current tool settings before applying.".into());
        }
        self.scope.finish_request(review, current, Some(&ticket.1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_cancelled_during_final_target_comparison_cannot_be_consumed() {
        use std::cell::Cell;
        struct Target<'a>(&'a Cell<usize>, &'a Cell<Option<Cancellation>>);
        impl PartialEq for Target<'_> {
            fn eq(&self, _: &Self) -> bool {
                self.0.set(self.0.get() + 1);
                if self.0.get() == 2
                    && let Some(request) = self.1.take()
                {
                    request.cancel();
                }
                true
            }
        }
        let count = Cell::new(0);
        let stop = Cell::new(None);
        let target = || Target(&count, &stop);
        let mut review = Review::default();
        let events = review.observe();
        review.import(include_bytes!("../../../examples/tools/VoiceLift.craftplugin")).unwrap();
        let offer = review.tool_offer(Host::FilmCraft).unwrap();
        let grant = review.enable_tool(&offer, target()).unwrap();
        let ticket = grant.begin(&review, &target()).unwrap();
        count.set(0);
        stop.set(Some(ticket.cancellation()));
        assert!(grant.finish(&review, &target(), &ticket).is_err());
        assert_eq!(count.get(), 2);
        assert_eq!(events.snapshot().last().unwrap().kind, crate::events::Kind::Cancelled);

        let grant = review.enable_tool(&offer, target()).unwrap();
        count.set(0);
        stop.set(Some(grant.cancellation()));
        assert!(grant.revalidate(&review, &target()).is_err());
        assert_eq!(count.get(), 2);
        assert_eq!(events.snapshot().last().unwrap().kind, crate::events::Kind::Cancelled);
    }

    #[test]
    fn inspection_cannot_grant_a_cleanup_and_empty_prefixes_fail() {
        let mut review = Review::default();
        review.import(include_bytes!("../../../examples/tools/CleanSlate.craftplugin")).unwrap();
        let read_only = review.tool_offer(Host::FilmCraft).unwrap();
        review.import(include_bytes!("../../../examples/tools/ClearCue.craftplugin")).unwrap();
        assert!(review.enable_tool(&read_only, ()).is_err());
        assert!(review.tool_offer(Host::PhotoCraft).is_err());
        for host in [Host::FilmCraft, Host::EffectCraft] {
            let offer = review.tool_offer(host).unwrap();
            assert_ne!(read_only.tool.command.permission(), offer.tool.command.permission());
        }
        review.import(include_bytes!("../../../examples/tools/ClearDraft.craftplugin")).unwrap();
        assert!(review.tool_offer(Host::PhotoCraft).is_ok());
        assert!(review.tool_offer(Host::EffectCraft).is_err());
        for prefix in ["", "  ", "A\nB", &"x".repeat(33)] {
            assert!(Command::RemoveMarker { prefix: prefix.into() }.validate().is_err());
            assert!(Command::RemoveEmptyLayer { prefix: prefix.into() }.validate().is_err());
        }
    }

    #[test]
    fn ordered_adjustments_require_a_bounded_nonempty_stack_and_valid_channels() {
        let c = craft_field::adjust::Curves::default();
        for n in 0..=5 {
            assert_eq!(Command::CurveStack(vec![c.clone(); n]).validate().is_ok(), (1..=4).contains(&n));
        }
        let mut bad = c.clone();
        bad.red[1][0] = bad.red[0][0];
        assert!(Command::CurveStack(vec![c, bad]).validate().is_err());
    }

    #[test]
    fn authored_tools_are_canonical_and_inert() {
        macro_rules! check {
            ($($name:literal),*)=>{$({
                let json=include_bytes!(concat!("../../../examples/tools/",$name,".json"));
                let packed=include_bytes!(concat!("../../../examples/tools/",$name,".craftplugin"));
                let tool=Tool::read(json).unwrap();
                assert_eq!(tool.pack().unwrap().as_slice(),packed, "{}", $name);
                let mut r=Review::default();
                assert!(!r.import(packed).unwrap().enabled);
                let d=r.descriptor().unwrap();
                assert_eq!(d.operation,tool.command.name());
                assert!(r.operation().is_none());
                for target in d.targets {
                    assert_eq!(r.tool_offer(target.host).is_ok(),target.refusal.is_none());
                }
            })*}
        }
        check!(
            "VoiceLift",
            "RoomReturn",
            "BrightPlate",
            "RecallMask",
            "PunchOut",
            "ReachArm",
            "Pendulum",
            "BlockFall",
            "Crosswind",
            "SilenceLift",
            "HarborTitles",
            "Downstroke",
            "RibbonTransfer",
            "WindowSweep",
            "DustGuard",
            "ProofFrame",
            "PinFollow",
            "HoldSteady",
            "ToneSplit",
            "SoftWeave",
            "TidalPlane",
            "SilkHelix",
            "MintIslands",
            "GridLines",
            "HandheldShift",
            "ReviewMovie",
            "ChannelProof",
            "SoftProof",
            "BranchScene",
            "RepeatKeys",
            "ProtectSkies",
            "RoomTone",
            "MainsCut",
            "StudioRim",
            "InkSpread",
            "BorrowLight",
            "PlacePrint",
            "DayWindow",
            "SendNotes",
            "ReceiveNotes",
            "MeasureLine",
            "ScreenPair",
            "GreenRoom",
            "RibbonSort",
            "WarmPrint",
            "SplitPrint",
            "HalfStep",
            "ShutterTrace"
        );
    }

    #[test]
    fn dedicated_pickers_do_not_offer_unrelated_film_tools() {
        let mut review = Review::default();
        review.import(include_bytes!("../../../examples/tools/Downstroke.craftplugin")).unwrap();
        let descriptor = review.descriptor().unwrap();
        let target = descriptor.targets.iter().find(|t| t.host == Host::FilmCraft).unwrap();
        assert!(Route::Tool.accepts(target.route));
        assert!(Route::Cues.accepts(target.route));
        assert!(!Route::Audio.accepts(target.route));
        assert!(!Route::Cues.accepts(Route::Tool));
        assert!(!Route::Tool.accepts(Route::Card));
    }

    #[test]
    fn only_the_latest_request_of_the_same_approval_can_commit() {
        let mut review = Review::default();
        let bytes = include_bytes!("../../../examples/tools/VoiceLift.craftplugin");
        review.import(bytes).unwrap();
        assert!(review.tool_offer(Host::PhotoCraft).is_err());
        let offer = review.tool_offer(Host::FilmCraft).unwrap();
        let grant = review.enable_tool(&offer, 0).unwrap();
        assert!(offer.is_current(&review));
        let interrupted = grant.begin(&review, &0).unwrap();
        assert!(grant.begin(&review, &1).is_err());
        assert!(interrupted.is_cancelled());
        assert!(grant.begin(&review, &0).is_err());
        let grant = review.enable_tool(&offer, 0).unwrap();
        let old = grant.begin(&review, &0).unwrap();
        let latest = grant.begin(&review, &0).unwrap();
        assert!(old.is_cancelled());
        assert!(!latest.is_cancelled());
        let other = review.enable_tool(&offer, 0).unwrap();
        assert!(other.finish(&review, &0, &latest).is_err());
        grant.finish(&review, &0, &latest).unwrap();
        assert!(latest.is_cancelled());
        let grant = review.enable_tool(&offer, 0).unwrap();
        let pending = grant.begin(&review, &0).unwrap();
        review.import(bytes).unwrap();
        assert!(!offer.is_current(&review));
        assert!(pending.is_cancelled());
        assert!(review.enable_tool(&offer, 0).is_err());
        assert!(grant.finish(&review, &0, &pending).is_err());
    }
}
