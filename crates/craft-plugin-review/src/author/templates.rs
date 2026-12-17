use super::{Draft, Reference};

/// Author-only sources. These are ordinary editable declarations, with no host registrations.
#[derive(Clone, Copy, Debug)]
pub struct Template {
    pub name: &'static str,
    pub operation: Reference,
    pub description: &'static str,
    /// Editor that this example demonstrates. Other editors can still accept its operation.
    pub showcase: Option<&'static str>,
    source: &'static [u8],
}

macro_rules! templates {
    (@editor) => { None };
    (@editor $editor:literal) => { Some($editor) };
    ($($op:ident $name:literal $description:literal $(=> $editor:literal)?),+ $(,)?) => {
        &[$(Template {
            name:$name, operation:Reference::$op, description:$description, showcase:templates!(@editor $($editor)?),
            source:include_bytes!(concat!("../../../../examples/recipes/",$name,".json")),
        }),+]
    };
}

impl Template {
    /// The first template for each operation supplies its default slider starter.
    pub const ALL: &'static [Self] = templates![
        Grade "Harbor" "Cool shadows and warm highlights.",
        Grade "Shoulder" "Roll off highlights with a movable knee while preserving channel ratios.",
        Grade "ColorRibbon" "Tint a narrow capsule of colors in a rotated red and green plane.",
        Grade "ToneWindow" "Map a brightness interval to two inks, with reversible endpoints.",
        Grade "ChiselKernel" "Sharpen horizontal detail with signed weights computed on a synthetic grid.",
        Grade "FeatherKernel" "Soften detail with a normalized separable tent filter.",
        Formation "OrbitPath" "Move solids around a three-point route drawn on the Shape panel.",
        Formation "Globe" "Rotate a sphere of evenly spaced levels with adjustable wraps.",
        Portrait "SplitWash" "Drag a line to blend two approved reference layers into the selection.",
        Portrait "EdgeSoft" "Smooth faint texture while preserving larger edges.",
        Pulse "Flicker" "Adjust isolated peaks and dips with independent strengths.",
        Grade "Indigo" "Mix three rounds of gentle contrast with a custom shadow color.",
        Grade "ColorDeck" "Balance eight brightness ranges with per-band RGB trims, tabs and a master mix.",
        Grade "Chromapath" "Design a cubic color path with a draggable curve, tint pad and split-tone controls.",
        Grade "Afterlight" "Extract bright regions and bloom in linear light.",
        Grade "LumaVeil" "Bloom the bright half of a scene with a neutral 12 pixel halo.",
        Grade "Aureole" "Diffuse highlights with perceptual light and a soft exponential tail.",
        Grade "LanternLight" "Spread highlights through a warm six-blade aperture.",
        Grade "NightGlass" "Layer a wide elliptical aperture with a fine cool halo.",
        Grade "PrismStop" "Shape a triangular highlight with a soft amber threshold.",
        Grade "TraceLight" "Color luminance edges from cyan through violet to amber.",
        Grade "Cutline" "Draw a vertical gradient on a cutout’s alpha edges and soften it with a halo.",
        Grade "NeonWeave" "Smooth the picture, isolate colored edges and spread them through two glow scales.",
        Grade "Porthole" "Bend the image outward with radial color separation and a vignette.",
        Grade "SilverDust" "Add repeatable fine-grained texture in linear light.",
        Grade "Glasshouse" "Layer CRT scanlines, light diffusion, curved glass and fixed grain.",
        Grade "Darkroom" "Sharpen detail before amber halation and seeded grain.",
        Grade "Firelight" "Layer a narrow amber glow over a broad warm haze in linear light.",
        Grade "Radiance" "Spread full highlight color with a twelve-pixel triangular falloff.",
        Grade "Twilight" "Rim warm diffused highlights with a cool contour.",
        Grade "Telecast" "Keep 360 scanlines across playback sizes with adjustable phase and brightness.",
        Grade "Monitor" "Shape green bloom beneath a resolution-aware 72-line screen.",
        Grade "LinePair" "Darken alternate rows with an optional phosphor grille and channel shift.",
        Grade "SoftPrism" "Layer three warm haloes over a narrow neutral core.",
        Grade "Airwave" "Sharpen a broadcast image, add a halo and separate the phosphors.",
        Grade "ColdPress" "Combine a relief kernel, turquoise contours and two scales of cold light.",
        Grade "LightMap" "Emphasize fine contours in amber with a broad cool outline.",
        Grade "Chisel" "Shape color relief with a custom directional kernel before bloom.",
        Grade "Clarity" "Sharpen fine detail in linear light with a custom 3 by 3 filter.",
        Grade "Rasterglass" "Show inline phosphor choices and named scanline levels with fine nudging.",
        Grade "Scanline" "Dial in phosphor and scanline depth.",
        Grade "Etch" "Draw warm light along luminance edges.",
        Grade "Phosphor" "Mix a cool bloom with an offset CRT grille.",
        Grade "Halation" "Stack three progressively wider halos.",
        Grade "Highbeam" "Bloom only linear highlights above a high threshold.",
        Grade "Nightwire" "Illuminate edges and add a switchable CRT finish after two bloom passes.",
        Timing "RippleTime" "Stagger selected layers over an editable eased frame range.",
        Timing "Upbeat" "Move every selected layer earlier by the same number of frames.",
        Timing "Relay" "Place layers end to end with an adjustable gap.",
        Timing "Headroom" "Shorten the start of each selected layer, preserving source timing.",
        Timing "Countdown" "Shorten layer ends by decreasing amounts in selection order.",
        Timing "KeyWave" "Spread selected transform keys without crossing other keys.",
        Timing "GlideKeys" "Set the incoming and outgoing influence of selected transform keys.",
        Timing "EchoEase" "Copy temporal easing from the first selected transform key to matching keys.",
        Timing "EchoValue" "Repeat the first selected transform value on matching selected keys.",
        Motion "Parade" "Stagger the position and opacity of selected layers.",
        Motion "Ricochet" "Drop selected 2D layers onto a floor and bounce their pivots apart.",
        Motion "PlumbLine" "Hold the first selected pivot and swing a connected row of layers.",
        Motion "Sail" "Stagger a rising, dipping entrance along five editable samples.",
        Motion "Cascade" "Ease text layers in with an adjustable fade.",
        Motion "Curtain" "Key a horizontal entrance without fading.",
        Formation "Drop" "Launch a row of spheres under gravity.",
        Formation "Coil" "Turn a helix of editable solids with time.",
        Formation "WireLantern" "Place solids on edge midpoints from a faceted OBJ lantern.",
        Formation "FanDrop" "Drop twenty-eight area-weighted samples from the faces of a fan.",
        Formation "Lanyard" "Anchor the first sphere and swing a spring chain.",
        Formation "Chime" "Drop a tethered chain onto a floor.",
        Grade "Marigold" "Recolor blooms using a two-class RGB classifier with eight editable centers.",
        Grade "Press" "Print a color, black or sepia image in whole steps with an optional negative.",
        Grade "Quay" "Preserve the original shadows as a split tone fades in.",
        Grade "Tritone" "Map shadows, midtones and highlights to three editable colors.",
        Grade "Sunrise" "Map brightness through an adjustable night, horizon and sun gradient.",
        Grade "Estuary" "Blend a color balance with a split-tone program from Portrait.",
        Grade "Dusk" "Lift deep blues and soften whites with an embedded 3D look.",
        Grade "Cove" "Shape a four-color palette over luminance with a cubic curve.",
        Grade "Copper" "Shift reds toward copper with a feathered color key.",
        Grade "Velvet" "Dye a band of related colors while protecting the shadows.",
        Grade "Duet" "Switch a two-color grade between Indigo, Rosewood and Sage.",
        Grade "Crossfade" "Move between two duotone palettes with one slider.",
        Beacon "Pendulum" "Swing a light along an adjustable path.",
        Beacon "Rebound" "Ease a light along its path and back again.",
        Beacon "Shade" "Paint a soft or hard holdout over a traveling light.",
        Beacon "Arctic" "Follow bright pixels with an icy streak.",
        Beacon "Orbit" "Move a warm light along a projected orbit.",
        Beacon "Solstice" "Animate a warm to cool light with changing size, ring and streak.",
        Beacon "Transit" "Choose a glide, wave or straight light path with coordinated colors.",
        Beacon "Contrail" "Change a light from a warm glide to a rapid violet wave.",
        Beacon "Lustre" "Sweep an icy light into a warm ember along a diagonal path.",
        Drift "Fireflies" "Pulse a swarm of moving lights.",
        Drift "Squall" "Pulse 4096 glints over four seconds with an adjustable glow floor.",
        Formation "Helix" "Arrange editable solids along a helix.",
        Formation "Crown" "Place 96 editable spheres along a scalloped 3D ring.",
        Formation "Auger" "Sweep a tapered coil of cones around its axis with editable cubic acceleration.",
        Formation "Carousel" "Group orbiting cylinders and offer camera follow at a selected distance.",
        Formation "Ribbon" "Blend a cubic bridge with the path of a swinging light.",
        Formation "Bridge" "Place a line of cubes along an editable 3D curve.",
        Formation "Festival" "Arrange colored bands of spheres along an arch.",
        Formation "Scatter" "Scatter spheres through a seeded volume.",
        Formation "Orrery" "Tilt a ring of brass spheres about a 3D axis.",
        Formation "Spindle" "Color, rotate and size each cube along a coil.",
        Formation "Turntable" "Rotate a helix over the layer span with an adjustable sweep.",
        Formation "Cadence" "Move a wave of color, size and orientation across a row of cubes.",
        Formation "Blossom" "Unfold a ring of cones in staggered order.",
        Dialogue "Crosstalk" "Suppress camera switches while voices overlap.",
        Dialogue "Underscore" "Shape music dips for solo speech and overlap while protecting camera cuts.",
        Dialogue "MicCheck" "Review microphone voting with an inline policy, named thresholds and precise steps.",
        Dialogue "Chair" "Pick microphone priority and decide whether to hold during overlap.",
        Dialogue "Minutes" "Review microphone activity above a meeting-room floor in intervals of at least 600 ms.",
        Dialogue "Interview" "Favor the starting microphone and protect the opening and closing.",
        Dialogue "Roundtable" "Hold each camera longer before switching.",
        Dialogue "Panel" "Choose microphone priorities or reduce cuts in a noisy room.",
        Dialogue "Crest" "Suppress microphone votes during unusually loud windows.",
        Dialogue "Handover" "Gradually transfer camera priority between two microphones.",
        Pulse "Lantern" "Stabilize exposure with shadow protection.",
        Pulse "Stabilize" "Dampen isolated flashes using neighboring frame measurements.",
        Pulse "Tape" "Ease into and out of flicker correction while shifting the balance from lift to reduction.",
        Pulse "Outlier" "Reject one-frame brightness spikes using the median of adjacent RGB measurements.",
        Pulse "Blink" "Correct isolated exposure jumps when neighboring frames agree.",
        Pulse "Daybreak" "Shift a clip from cool dawn to warm daylight over an adjustable interval.",
        Pulse "Footlights" "Adapt shadow lift, highlight protection and color to each measured frame.",
        Pulse "Cast" "Balance temperature and tint against the mean color of each frame.",
        Pulse "Rangefinder" "Adapt shadow lift, highlight rolloff and contrast to measured tonal regions.",
        Pulse "Refrain" "Repeat a color sweep on each shot while preserving exposure at the cut.",
        Portrait "Prism" "Split tones between ink and paper colors.",
        Portrait "Ripples" "Center light ripples with a draggable XY control.",
        Portrait "Inkstone" "Tint a selection with five inks from deep violet to ivory.",
        Portrait "Trio" "Blend two read-only image layers through draggable soft circles with adjustable overlap.",
        Portrait "Vane" "Etch a radial foil pattern with folded polar coordinates and four octaves of noise.",
        Portrait "Portal" "Blend an explicitly chosen second layer around a draggable, feathered oval.",
        Portrait "Texture" "Boost local texture and lift tone.",
        Portrait "Moon" "Paint a shaded sphere with pressure-sensitive brushes.",
        Portrait "Locket" "Shade a metal sphere with a movable edge and a polished highlight.",
        Portrait "Newsprint" "Screen an image with adjustable ink dots.",
        Portrait "Dapple" "Darken an irregular border with soft procedural grain.",
        Portrait "Relief" "Relight a raised surface using image brightness, a direction and two colors.",
        Portrait "Silk" "Soften flat texture and preserve larger details.",
        Portrait "Woodcut" "Map signed detail to paper and ink with adjustable brush falloff.",
        Portrait "Impression" "Trace details in cyan, charcoal or plum.",
        Portrait "Screenprint" "Quantize the wash beneath continuous ink outlines.",
        Portrait "Batik" "Separate local detail into four distinct ink colors.",
        Portrait "Ripple" "Displace the selected colors along a radial wave with a soft edge.",
        Portrait "Fringe" "Separate red and blue along an adjustable direction.",
        Portrait "Frost" "Bend selected colors with a pair of smooth noise fields.",
        Mend "Dust" "Repair dust specks and hairlines with donor pixels.",
        Grade "HoneyAnamorph" "Balance a cool pinpoint bloom against a warm anamorphic flare." => "EffectCraft",
        Grade "CabinetSignal" "Sharpen pixels, misalign phosphors and deepen CRT scanlines." => "EffectCraft",
        Grade "MetroInk" "Trace a skyline in neon and suppress fine texture." => "EffectCraft",
        Drift "TokenRush" "Burst gold particles on a pickup beat and reverse part of their flight." => "EffectCraft",
        Beacon "Switchback" "Sweep a streak across two lanes and flash a ring at the turn." => "EffectCraft",
        Motion "CurtainCall" "Reveal a title one word at a time with a staggered bow." => "EffectCraft",
        Motion "DockSnap" "Snap icons into place with a spring-like overshoot." => "EffectCraft",
        Timing "BreathKeys" "Vary incoming and outgoing ease across selected keyframes." => "EffectCraft",
        Formation "InfinityMarquee" "Wrap colored beads around a rotating 3D figure eight." => "EffectCraft",
        Motion "CharmToss" "Throw a chain of badges into a bouncing floor simulation." => "EffectCraft",
        Grade "TideAndBrass" "Split the midtones into teal shadows and golden highlights." => "FilmCraft",
        Grade "SilverRetain" "Mix a bleach bypass look with selective highlight color." => "FilmCraft",
        Grade "GreenSpill" "Neutralize excess green spill from a backdrop without generating a matte." => "FilmCraft",
        Grade "TailLight" "Build two scales of red film halation around bright lights." => "FilmCraft",
        Grade "VeilAndThread" "Add diffusion to highlights and sharpen fine edges afterward." => "FilmCraft",
        Pulse "SteadyInterior" "Deflicker uneven lighting while protecting large changes." => "FilmCraft",
        Pulse "CutCadence" "Add contrast and color accents that restart at detected cuts." => "FilmCraft",
        Pulse "WindowSeat" "Lift dim interiors in shots with bright windows." => "FilmCraft",
        Dialogue "PodcastPace" "Weight interview camera cuts toward sustained speech and a host introduction." => "FilmCraft",
        Dialogue "PresenterBed" "Shape music ducking separately from presenter and guest camera votes." => "FilmCraft",
        Portrait "CheekWeave" "Smooth warm skin color speckles while preserving fine brightness detail." => "PhotoCraft",
        Portrait "PaperBite" "Sharpen print contours while holding back bright halos and noise." => "PhotoCraft",
        Portrait "BracketBridge" "Combine a middle exposure with bright and dark reference layers." => "PhotoCraft",
        Portrait "WindowDodge" "Place a soft oval of local dodge or burn with a draggable handle." => "PhotoCraft",
        Portrait "PinpointClean" "Suppress isolated color outliers using nearby pixels." => "PhotoCraft",
        Portrait "LinenScreen" "Weave diagonal halftone lines into a two-direction ink screen." => "PhotoCraft",
        Grade "SeaGlassKey" "Keep cyan color in a muted picture and optionally shift its hue." => "PhotoCraft",
        Grade "CarbonRose" "Print a duotone in deep carbon and rose with an adjustable midpoint." => "PhotoCraft",
        Grade "StarPorcelain" "Shape bright reflections into warm four-sided glints." => "PhotoCraft",
        Mend "BackdropPatch" "Repair dust and scuffs on a neutral backdrop with two pressure brushes." => "PhotoCraft",
    ];

    /// Select by the intended tutorial host, separately from compatibility.
    pub fn featured_for(&self, editor: Option<&str>) -> bool {
        self.showcase.is_some_and(|name| editor.is_none_or(|editor| name.eq_ignore_ascii_case(editor)))
    }

    pub fn named(name: &str) -> Result<Self, String> {
        Self::ALL
            .iter()
            .find(|t| t.name.eq_ignore_ascii_case(name))
            .copied()
            .ok_or_else(|| format!("Unknown template {name:?}. Use craft-ext templates."))
    }

    pub fn create(self, id: &str) -> Result<Draft, String> {
        let mut draft = Draft::read(self.source)?;
        if draft.settings.operation() != self.operation {
            return Err("This template does not match its adapter.".into());
        }
        draft.id = id.into();
        draft.recipe()?;
        Ok(draft)
    }
}

/// Search metadata and actual review requirements for one editable example.
/// This owns no session, grant, imported file or preview.
#[derive(Debug)]
pub struct TemplateInfo {
    pub template: Template,
    /// Digest of the canonical package before any edits or ID changes.
    pub digest: String,
    pub api: [u16; 2],
    pub destinations: Vec<crate::Destination>,
    pub permission: &'static str,
    pub field: Option<crate::recipe::FieldInfo>,
    pub required: crate::Capabilities,
    pub controls: Vec<String>,
    pub variations: Vec<String>,
    terms: String,
}

impl Template {
    /// Build the index from the same canonical bytes a picker would review.
    pub fn info(self) -> Result<TemplateInfo, String> {
        let draft = Draft::parse(self.source)?;
        if draft.settings.operation() != self.operation {
            return Err("Template operation does not match the recipe.".into());
        }
        let mut terms = format!("{} {} {}", self.name, self.operation.name(), self.description);
        if let Some(lines) = &draft.program {
            for line in lines {
                terms.push(' ');
                terms.push_str(line);
            }
        }
        let recipe = draft.lower()?;
        let mut review = crate::Review::default();
        let digest = review.import(&recipe.pack()?)?.digest;
        let offer = review.offer_with(self.operation, crate::Capabilities::ALL)?;
        let destinations = offer.destinations();
        if let Some(editor) = self.showcase {
            if !destinations.iter().any(|d| d.editor == editor && d.compatible.is_ok()) {
                return Err(format!("Showcase template {} does not support {editor}.", self.name));
            }
            terms.push_str(" showcase");
        }
        let controls: Vec<_> = offer.controls.iter().map(|c| c.label.clone()).chain(offer.colors.iter().map(|c| c.label.clone())).collect();
        let variations: Vec<_> = offer.variations.iter().map(|v| v.name.clone()).collect();
        for name in controls.iter().chain(&variations) {
            terms.push(' ');
            terms.push_str(name);
        }
        for editor in destinations.iter().filter(|d| d.compatible.is_ok()) {
            terms.push(' ');
            terms.push_str(editor.editor);
        }
        let required = offer.required;
        for (present, label) in [
            (required.outputs, "multiple outputs"),
            (required.variations, "variation"),
            (required.sliders, "slider"),
            (required.colors, "color picker"),
            (required.mask_paint, "mask brush"),
            (required.pressure, "pressure"),
            (required.raster, "raster"),
            (required.offset_samples, "offset sample"),
            (required.lut, "cube lut"),
            (required.convolution, "custom convolution kernel filter"),
            (required.optics, "optics multipass linear hdr"),
            (required.optics_v7, "aperture polygon iris highlight bokeh"),
            (required.optics_v6, "gradient contour neon outline edges"),
            (
                recipe.optics.as_ref().is_some_and(|p| p.passes.iter().any(|v| matches!(v, crate::recipe::optics::Pass::Lens { .. }))),
                "barrel lens vignette",
            ),
            (recipe.optics.as_ref().is_some_and(|p| p.passes.iter().any(|v| matches!(v, crate::recipe::optics::Pass::Grain { .. }))), "seeded grain"),
            (
                recipe.optics.as_ref().is_some_and(|p| p.passes.iter().any(|v| matches!(v, crate::recipe::optics::Pass::Diffusion { .. }))),
                "exponential diffusion",
            ),
            (required.timing, "layer timing keyframe easing sequence trim"),
            (required.motion, "motion layer keyframes"),
            (required.simulation && !required.layer_contacts, "sphere contacts"),
            (required.layer_contacts, "selected 2D pivot contacts"),
            (required.panel_tools, "panel stops units nudge inline"),
            (required.conditional_controls, "conditional panel"),
            (required.frame_signals, "frame measurements"),
            (required.reference, "reference layer compositing"),
            (required.second_reference, "second read-only reference"),
            (required.uv, "canvas uv"),
            (required.neighbors, "neighbors temporal"),
            (required.tool_defaults, "native tool defaults"),
            (required.discrete, "discrete controls"),
            (required.object_time, "animated motion"),
        ] {
            if present {
                terms.push(' ');
                terms.push_str(label);
            }
        }
        Ok(TemplateInfo {
            template: self,
            digest,
            api: recipe.api,
            destinations,
            permission: offer.permission,
            field: offer.field,
            required,
            controls,
            variations,
            terms: terms.to_lowercase(),
        })
    }

    /// Evaluate each example independently. Report a broken example without hiding the rest.
    pub fn index() -> &'static [Result<TemplateInfo, String>] {
        static INDEX: std::sync::OnceLock<Vec<Result<TemplateInfo, String>>> = std::sync::OnceLock::new();
        INDEX.get_or_init(|| Self::ALL.iter().map(|t| t.info().map_err(|e| format!("{} · {e}", t.name))).collect())
    }

    /// Match bundled metadata by content, even if the package file was renamed.
    pub fn by_digest(digest: &str) -> Option<&'static TemplateInfo> {
        Self::index().iter().flatten().find(|info| info.digest == digest)
    }

    /// Match every search term against a template. Only compatible destinations satisfy the editor filter.
    pub fn search<'a>(query: &str, editor: Option<&'a str>) -> impl Iterator<Item = &'static TemplateInfo> + 'a {
        let words = query.to_lowercase();
        Self::index().iter().filter_map(|item| item.as_ref().ok()).filter(move |info| {
            editor.is_none_or(|name| info.destinations.iter().any(|d| d.compatible.is_ok() && d.editor.eq_ignore_ascii_case(name)))
                && words.split_whitespace().all(|word| info.terms.contains(word))
        })
    }
}
