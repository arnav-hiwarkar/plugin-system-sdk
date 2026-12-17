//! Editable cubic geometry only. Import never creates a grant or a host binding.
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{MapAccess, Visitor, value::MapAccessDeserializer},
};

pub const SCHEMA_ID: &str = "craft.art.1";
pub const MAX_BYTES: usize = 512 * 1024;
pub const MAX_SUBPATHS: usize = 64;
pub const MAX_KNOTS: usize = 2048;
pub type Point = [f64; 2];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    EffectCraft,
    PhotoCraft,
}

/// [a,b,c,d,e,f] maps (x,y) to (ax+cy+e, bx+dy+f).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Affine(pub [f64; 6]);

impl Affine {
    pub const IDENTITY: Self = Self([1., 0., 0., 1., 0., 0.]);

    fn validate(self) -> Result<(), String> {
        let [a, b, c, d, _, _] = self.0;
        if !self.0.iter().all(|v| v.abs() <= 1e6) || (a * d - b * c).abs() < 1e-12 {
            return Err("Use a finite, invertible 2D transform within the art limits.".into());
        }
        Ok(())
    }

    fn apply(self, [x, y]: Point) -> Point {
        let [a, b, c, d, e, f] = self.0;
        [a * x + c * y + e, b * x + d * y + f]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Knot {
    pub anchor: Point,
    pub in_ctrl: Point,
    pub out_ctrl: Point,
    pub smooth: bool,
}

impl Knot {
    pub fn from_relative(anchor: Point, incoming: Point, outgoing: Point) -> Self {
        let absolute = |[x, y]: Point| [anchor[0] + x, anchor[1] + y];
        Self { anchor, in_ctrl: absolute(incoming), out_ctrl: absolute(outgoing), smooth: false }
    }

    pub fn tangents(self) -> [Point; 2] {
        [self.in_ctrl, self.out_ctrl].map(|[x, y]| [x - self.anchor[0], y - self.anchor[1]])
    }

    fn mapped(self, transform: Affine) -> Result<Self, String> {
        let [anchor, in_ctrl, out_ctrl] = [self.anchor, self.in_ctrl, self.out_ctrl].map(|p| transform.apply(p));
        if ![anchor, in_ctrl, out_ctrl].into_iter().flatten().all(|v| v.abs() <= 1e6) {
            return Err("Keep every anchor and control within ±1000000 pixels.".into());
        }
        Ok(Self { anchor, in_ctrl, out_ctrl, ..self })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Subpath {
    pub closed: bool,
    #[serde(deserialize_with = "objects")]
    pub knots: Vec<Knot>,
}

/// Local coordinates → source canvas pixels. The destination mapping is host-owned.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Object<Wire>")]
pub struct Art {
    pub schema: String,
    pub origin: Origin,
    pub canvas: [u32; 2],
    pub to_canvas: Affine,
    pub subpaths: Vec<Subpath>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    schema: String,
    origin: String,
    canvas: [u32; 2],
    to_canvas: Affine,
    #[serde(deserialize_with = "objects")]
    subpaths: Vec<Subpath>,
}

// Serde's derived struct decoder also accepts positional arrays. Require named
// fields at every record boundary without collapsing duplicate keys into a map.
struct Object<T>(T);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Object<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Record<T>(std::marker::PhantomData<T>);
        impl<'de, T: Deserialize<'de>> Visitor<'de> for Record<T> {
            type Value = Object<T>;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("an art object")
            }
            fn visit_map<M: MapAccess<'de>>(self, m: M) -> Result<Self::Value, M::Error> {
                T::deserialize(MapAccessDeserializer::new(m)).map(Object)
            }
        }
        d.deserialize_map(Record(std::marker::PhantomData))
    }
}

fn objects<'de, T: Deserialize<'de>, D: Deserializer<'de>>(d: D) -> Result<Vec<T>, D::Error> {
    Ok(Vec::<Object<T>>::deserialize(d)?.into_iter().map(|v| v.0).collect())
}

impl TryFrom<Object<Wire>> for Art {
    type Error = String;
    fn try_from(Object(w): Object<Wire>) -> Result<Self, String> {
        let origin = match w.origin.as_str() {
            "effect_craft" => Origin::EffectCraft,
            "photo_craft" => Origin::PhotoCraft,
            _ => return Err("Unknown art origin.".into()),
        };
        let art = Self { schema: w.schema, origin, canvas: w.canvas, to_canvas: w.to_canvas, subpaths: w.subpaths };
        art.validate()?;
        Ok(art)
    }
}

/// Immutable association with the exact input bytes, including whitespace.
#[derive(Debug)]
pub struct Import {
    art: Art,
    digest: String,
}

impl Import {
    pub fn art(&self) -> &Art {
        &self.art
    }
    pub fn digest(&self) -> &str {
        &self.digest
    }
}

impl Art {
    /// Publish the exact reviewed bytes to a new file in a host-approved local directory.
    /// Validation and staging must both succeed before the destination becomes visible.
    pub fn save_new(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
        Self::read(bytes)?;
        crate::output::StagedFile::prepare(path, bytes, || Ok(()))?.publish()
    }

    pub fn read(bytes: &[u8]) -> Result<Import, String> {
        if bytes.len() > MAX_BYTES {
            return Err("Art exceeds 512 KiB.".into());
        }
        let art = serde_json::from_slice(bytes).map_err(|e| format!("Invalid art. {e}"))?;
        Ok(Import { art, digest: crate::package_digest(bytes) })
    }

    pub fn write(&self) -> Result<Vec<u8>, String> {
        self.validate()?;
        let bytes = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        if bytes.len() > MAX_BYTES {
            return Err("Art exceeds 512 KiB.".into());
        }
        Ok(bytes)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema != SCHEMA_ID || !self.canvas.iter().all(|n| (1..=100_000).contains(n)) {
            return Err("Use craft.art.1 with canvas dimensions from 1 to 100000 pixels.".into());
        }
        self.to_canvas.validate()?;
        if !(1..=MAX_SUBPATHS).contains(&self.subpaths.len()) {
            return Err("Supply 1–64 subpaths.".into());
        }
        let mut remaining = MAX_KNOTS;
        for path in &self.subpaths {
            if !(2..=remaining).contains(&path.knots.len()) {
                return Err("Supply at least two knots per subpath and at most 2048 in total.".into());
            }
            remaining -= path.knots.len();
            for knot in &path.knots {
                knot.mapped(Affine::IDENTITY)?;
                knot.mapped(self.to_canvas)?;
            }
        }
        Ok(())
    }

    /// Apply the source transform first, then the reviewed canvas-to-target
    /// transform. Returned controls remain absolute in target coordinates.
    pub fn mapped(&self, canvas_to_target: Affine) -> Result<Vec<Subpath>, String> {
        self.validate()?;
        canvas_to_target.validate()?;
        let mut paths = self.subpaths.clone();
        for path in &mut paths {
            for knot in &mut path.knots {
                *knot = knot.mapped(self.to_canvas)?.mapped(canvas_to_target)?;
            }
        }
        Ok(paths)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const EXAMPLE: &str = include_str!("../../../examples/art/ribbon.json");

    #[test]
    fn write_new_preserves_exact_bytes_and_an_existing_destination() {
        let dir = std::env::temp_dir().join(format!("craft-art-new-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("shape.json");
        assert!(Art::save_new(&file, b"{}").is_err());
        assert!(!file.exists());
        Art::save_new(&file, EXAMPLE.as_bytes()).unwrap();
        let changed = format!("{EXAMPLE} ");
        assert!(Art::save_new(&file, changed.as_bytes()).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), EXAMPLE.as_bytes());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_file(&file).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn exact_input_identity_and_native_round_trip() {
        let input = Art::read(EXAMPLE.as_bytes()).unwrap();
        let compact = input.art().write().unwrap();
        let reread = Art::read(&compact).unwrap();
        assert_eq!(input.art(), reread.art());
        assert_ne!(input.digest(), reread.digest());
        assert_eq!(input.digest(), crate::package_digest(EXAMPLE.as_bytes()));
        let mut pc = input.art().clone();
        pc.origin = Origin::PhotoCraft;
        pc.subpaths = pc.mapped(Affine::IDENTITY).unwrap();
        pc.to_canvas = Affine::IDENTITY;
        assert_eq!(Art::read(&pc.write().unwrap()).unwrap().art(), &pc);
    }

    #[test]
    fn mapping_order_and_relative_handles_survive_rotation() {
        let input = Art::read(EXAMPLE.as_bytes()).unwrap();
        let paths = input.art().mapped(Affine([0., 1., -1., 0., 100., -5.])).unwrap();
        assert!(!paths[0].closed && paths[1].closed);
        let knot = paths[0].knots[0];
        assert!(knot.smooth);
        assert_eq!(knot.anchor, [10., 35.]);
        assert_eq!(knot.tangents(), [[6., -2.], [-6., 2.]]);
        let [incoming, outgoing] = knot.tangents();
        let ec = Knot::from_relative(knot.anchor, incoming, outgoing);
        assert_eq!(ec.in_ctrl, knot.in_ctrl);
        assert_eq!(ec.out_ctrl, knot.out_ctrl);
        assert!(!ec.smooth);
    }

    #[test]
    fn no_extra_records_fields_or_authority() {
        for (before, after) in [
            ("craft.art.1", "craft.art.2"),
            ("effect_craft", "unknown"),
            ("[640, 480]", "[0, 480]"),
            ("[640, 480]", "[640, 480, 1]"),
            ("[2, 0, 0, 3, 20, 30]", "[1, 2, 2, 4, 0, 0]"),
            ("[10, 20]", "[999999, 20]"),
            ("[9, 18]", "[1e999, 18]"),
            (r#""origin":"#, r#""approved":true,"origin":"#),
            (r#""closed":"#, r#""closed":true,"closed":"#),
            (r#""smooth":"#, r#""url":"asset","smooth":"#),
            (r#"{"anchor": [10, 20], "in_ctrl": [9, 18], "out_ctrl": [11, 22], "smooth": true}"#, "[[10,20],[9,18],[11,22],true]"),
        ] {
            let bad = EXAMPLE.replacen(before, after, 1);
            assert_ne!(bad, EXAMPLE);
            assert!(serde_json::from_str::<Art>(&bad).is_err(), "{after}");
            assert!(Art::read(bad.as_bytes()).is_err());
        }
        assert!(Art::read(format!("{EXAMPLE}{{}}").as_bytes()).is_err());
        assert!(Art::read(format!("{EXAMPLE}{}", " ".repeat(MAX_BYTES)).as_bytes()).is_err());
    }

    #[test]
    fn enforce_aggregate_limits_and_revalidate_mutations() {
        let mut art = Art::read(EXAMPLE.as_bytes()).unwrap().art().clone();
        assert!(art.mapped(Affine([1., 0., 0., 1., 1e6, 0.])).is_err());
        assert!(art.mapped(Affine([1., 0., 0., 0., 0., 0.])).is_err());
        let path = art.subpaths[0].clone();
        art.subpaths = vec![path.clone(); MAX_SUBPATHS + 1];
        assert!(art.write().is_err());
        art.subpaths = vec![path.clone(); 2];
        art.subpaths[0].knots.resize(MAX_KNOTS - 2, path.knots[0]);
        let bytes = art.write().unwrap();
        assert!(Art::read(&bytes).is_ok());
        art.subpaths[1].knots.push(path.knots[0]);
        assert!(art.write().is_err());
        assert!(Art::read(&serde_json::to_vec(&art).unwrap()).is_err());
        art.subpaths = vec![path];
        art.subpaths[0].knots[0].out_ctrl[0] = f64::NAN;
        assert!(art.write().is_err());
        art.subpaths[0].knots.remove(0);
        assert!(art.write().is_err());
    }
}
