use super::{Draft, Reference};

/// Author-only sources. These are ordinary editable declarations, with no host registrations.
#[derive(Clone, Copy, Debug)]
pub struct Template {
    pub name: &'static str,
    pub operation: Reference,
    pub description: &'static str,
    source: &'static [u8],
}

macro_rules! templates {
    ($($op:ident $name:literal $description:literal),+ $(,)?) => {
        &[$(Template {
            name:$name, operation:Reference::$op, description:$description,
            source:include_bytes!(concat!("../../../../examples/recipes/",$name,".json")),
        }),+]
    };
}

impl Template {
    /// The first template for each operation supplies its default slider starter.
    pub const ALL: &'static [Self] = templates![
        Grade "Harbor" "Cool shadows and warm highlights.",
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
        Formation "Helix" "Arrange editable solids along a helix.",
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
        Dialogue "Interview" "Favor the starting microphone and protect the opening and closing.",
        Dialogue "Roundtable" "Hold each camera longer before switching.",
        Dialogue "Panel" "Choose microphone priorities or reduce cuts in a noisy room.",
        Dialogue "Crest" "Suppress microphone votes during unusually loud windows.",
        Dialogue "Handover" "Gradually transfer camera priority between two microphones.",
        Pulse "Lantern" "Stabilize exposure with shadow protection.",
        Pulse "Daybreak" "Shift a clip from cool dawn to warm daylight over an adjustable interval.",
        Pulse "Footlights" "Adapt shadow lift, highlight protection and color to each measured frame.",
        Pulse "Cast" "Balance temperature and tint against the mean color of each frame.",
        Pulse "Rangefinder" "Adapt shadow lift, highlight rolloff and contrast to measured tonal regions.",
        Pulse "Refrain" "Repeat a color sweep on each shot while preserving exposure at the cut.",
        Portrait "Prism" "Split tones between ink and paper colors.",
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
    ];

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
