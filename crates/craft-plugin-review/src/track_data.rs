//! Portable square-pixel perspective measurements and reference-space corrections.
use crate::field::{perspective as pin, tracking::Evidence};
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{MapAccess, SeqAccess, Visitor, value::MapAccessDeserializer},
};
use std::{
    fs::{self, File},
    io::Read,
    path::Path,
};

pub const SCHEMA_ID: &str = "craft.track.1";
pub const MAX_BYTES: usize = 256 * 1024;
pub const MAX_FRAMES: usize = 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub size: [u32; 2],
    pub origin: [u32; 2],
    pub crop: [u32; 2],
    /// Frames per second, numerator then denominator.
    pub rate: [i64; 2],
    /// Zero-based frame number in the source footage.
    pub first: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Destination {
    pub size: [u32; 2],
    pub rate: [i64; 2],
    /// Source frame at the start of the reviewed destination range.
    pub first: i64,
    pub available: usize,
    pub stabilize: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    schema: String,
    #[serde(deserialize_with = "record")]
    source: Source,
    #[serde(deserialize_with = "bounded::<_, _, MAX_FRAMES>")]
    frames: Vec<Sample>,
    #[serde(deserialize_with = "bounded::<_, _, { 4 * MAX_FRAMES }>")]
    keys: Vec<Key>,
}

fn bounded<'de, D: Deserializer<'de>, T: Deserialize<'de>, const N: usize>(d: D) -> Result<Vec<T>, D::Error> {
    struct Items<T, const N: usize>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>, const N: usize> Visitor<'de> for Items<T, N> {
        type Value = Vec<T>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "at most {N} entries")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<T>, A::Error> {
            let mut items = Vec::new();
            while let Some(item) = seq.next_element()? {
                if items.len() == N {
                    return Err(serde::de::Error::invalid_length(N + 1, &self));
                }
                items.push(item);
            }
            Ok(items)
        }
    }
    d.deserialize_seq(Items::<T, N>(std::marker::PhantomData))
}

fn record<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<T, D::Error> {
    struct Object<T>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>> Visitor<'de> for Object<T> {
        type Value = T;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a named track record")
        }
        fn visit_map<M: MapAccess<'de>>(self, m: M) -> Result<T, M::Error> {
            T::deserialize(MapAccessDeserializer::new(m))
        }
    }
    d.deserialize_map(Object(std::marker::PhantomData))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Sample {
    Manual([[f32; 2]; 4]),
    Matched([[f32; 2]; 4], [f32; 4]),
    Feature(usize, f32),
    Geometry,
    NeedsAnchor,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Key(usize, usize, [String; 2]);

impl Sample {
    fn capture(frame: Result<&pin::Frame, pin::Loss>) -> Result<Self, String> {
        Ok(match frame {
            Ok(f) => {
                let points = f.measured.map(|p| p.map(|v| v as f32));
                if f.evidence == [Evidence::Manual; 4] {
                    Self::Manual(points)
                } else {
                    let mut confidence = [0.; 4];
                    for (value, e) in confidence.iter_mut().zip(f.evidence) {
                        let Evidence::Matched { confidence: c } = e else {
                            return Err("Expected four matched points.".into());
                        };
                        *value = c;
                    }
                    Self::Matched(points, confidence)
                }
            }
            Err(pin::Loss::Feature { corner, confidence }) => Self::Feature(corner, confidence),
            Err(pin::Loss::Geometry) => Self::Geometry,
            Err(pin::Loss::NeedsAnchor) => Self::NeedsAnchor,
            Err(pin::Loss::Correction) => return Err("Missing raw measurement.".into()),
        })
    }

    fn points(&self) -> Option<pin::Quad> {
        match self {
            Self::Manual(q) | Self::Matched(q, _) => Some(q.map(|p| p.map(f64::from))),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Track {
    wire: Wire,
    keys: Vec<pin::Key>,
    frames: Vec<Result<pin::Frame, pin::Loss>>,
}

#[derive(Clone, Debug)]
pub struct Import {
    track: Track,
    digest: String,
}

impl Import {
    pub fn track(&self) -> &Track {
        &self.track
    }
    /// Lowercase SHA-256 over every input byte, including whitespace.
    pub fn digest(&self) -> &str {
        &self.digest
    }
}

impl Track {
    pub fn capture(source: Source, solve: &pin::Solve, keys: &[pin::Key]) -> Result<Self, String> {
        if keys.len() > 4 * MAX_FRAMES {
            return Err("Too many corrections.".into());
        }
        let raw = solve.plan(&[], || false).map_err(|e| format!("Cannot read solve. {e:?}"))?;
        let frames = (0..=MAX_FRAMES).map_while(|i| raw.seek(i)).map(Sample::capture).collect::<Result<_, _>>()?;
        let keys = keys.iter().map(|k| Key(k.frame, k.corner, k.offset.map(|v| v.to_string()))).collect();
        Self::decode(Wire { schema: SCHEMA_ID.into(), source, frames, keys })
    }

    pub fn read(bytes: &[u8]) -> Result<Import, String> {
        if bytes.len() > MAX_BYTES {
            return Err("Track exceeds 256 KiB.".into());
        }
        let mut d = serde_json::Deserializer::from_slice(bytes);
        let wire = record(&mut d).map_err(|_| "Invalid track record.")?;
        d.end().map_err(|_| "Unexpected data after track.")?;
        Ok(Import { track: Self::decode(wire)?, digest: crate::package_digest(bytes) })
    }

    pub fn open(path: &Path) -> Result<Import, String> {
        if !path.is_absolute() || !fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && m.len() <= MAX_BYTES as u64) {
            return Err("Choose a regular local track file up to 256 KiB.".into());
        }
        let file = File::open(path).map_err(|e| e.to_string())?;
        if !file.metadata().map_err(|e| e.to_string())?.is_file() {
            return Err("Expected a regular track file.".into());
        }
        let mut bytes = Vec::new();
        file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        Self::read(&bytes)
    }

    pub fn write(&self) -> Result<Vec<u8>, String> {
        let bytes = serde_json::to_vec(&self.wire).map_err(|e| e.to_string())?;
        if bytes.len() > MAX_BYTES {
            return Err("Track exceeds 256 KiB.".into());
        }
        Ok(bytes)
    }

    /// Exclusively create the host-selected file and return its exact byte digest.
    pub fn save(&self, path: &Path) -> Result<String, String> {
        if !path.is_absolute() {
            return Err("Choose an absolute track file.".into());
        }
        let bytes = self.write()?;
        crate::output::StagedFile::prepare(path, &bytes, || Ok(()))?.publish()?;
        Ok(crate::package_digest(&bytes))
    }

    pub fn source(&self) -> Source {
        self.wire.source
    }
    pub fn len(&self) -> usize {
        self.frames.len()
    }
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }
    pub fn keys(&self) -> Vec<pin::Key> {
        self.keys.clone()
    }
    pub fn frame(&self, index: usize) -> Option<Result<pin::Frame, pin::Loss>> {
        self.frames.get(index).copied()
    }

    fn decode(wire: Wire) -> Result<Self, String> {
        let Source { size, origin, crop, rate, first } = wire.source;
        let n = wire.frames.len();
        if wire.schema != SCHEMA_ID
            || !(2..=MAX_FRAMES).contains(&n)
            || wire.keys.len() > 4 * n
            || !rate.into_iter().all(|v| (1..=1_000_000).contains(&v))
            || first < 0
            || first.checked_add(n as i64 - 1).is_none()
            || (0..2)
                .any(|i| !(32..=16384).contains(&size[i]) || !(32..=1024).contains(&crop[i]) || crop[i] > size[i] || origin[i] > size[i] - crop[i])
            || size[0] * size[1] > 33_554_432
            || crop[0] * crop[1] * n as u32 > 32 * 1024 * 1024
        {
            return Err("Invalid track version, source geometry, frame range or rate.".into());
        }
        let mut keys = Vec::new();
        let mut previous = None;
        for &Key(frame, corner, ref xy) in &wire.keys {
            let parse = |s: &str| s.parse::<f64>().ok().filter(|v| v.abs() <= 65536. && v.to_string() == s).ok_or("Invalid correction offset.");
            if corner >= 4 || previous.is_some_and(|p| p >= (frame, corner)) || wire.frames.get(frame).and_then(Sample::points).is_none() {
                return Err("Use sorted unique corrections on measured corners.".into());
            }
            previous = Some((frame, corner));
            keys.push(pin::Key { frame, corner, offset: [parse(&xy[0])?, parse(&xy[1])?] });
        }
        let frames = evaluate(&wire.frames, crop, &keys)?;
        Ok(Self { wire, frames, keys })
    }

    /// Map one-to-one onto adjacent destination times verified by the host.
    pub fn pins(&self, destination: Destination) -> Result<Vec<pin::Quad>, String> {
        let Source { size, origin, crop, rate, first } = self.source();
        if destination.size != size || destination.rate != rate || destination.first != first || destination.available < self.len() {
            return Err("Match source size, frame rate, first frame and available range.".into());
        }
        let [x, y] = origin.map(|v| f64::from(v) + 0.5);
        let [w, h] = size.map(f64::from);
        self.frames
            .iter()
            .enumerate()
            .map(|(i, result)| {
                let frame = result.as_ref().map_err(|loss| format!("Lost frame {i}. {loss:?}"))?;
                if !destination.stabilize {
                    if !inside(frame.corrected, crop) {
                        return Err(format!("Correction leaves the crop at frame {i}."));
                    }
                    return Ok(frame.corrected.map(|[u, v]| [u + x, v + y]));
                }
                let unsafe_warp = || format!("Unsafe full-frame stabilization at frame {i}.");
                let warp = frame.transform.stabilization;
                for map in [warp, frame.transform.placement] {
                    map.matrix_for([-x, -y], [w - x, h - y]).ok_or_else(unsafe_warp)?;
                }
                let mut points = [[0., 0.], [w, 0.], [w, h], [0., h]];
                for point in &mut points {
                    let [u, v] = warp.map([point[0] - x, point[1] - y]).ok_or_else(unsafe_warp)?;
                    if u.abs() > 2. * w || v.abs() > 2. * h {
                        return Err(unsafe_warp());
                    }
                    *point = [u + x, v + y];
                }
                Ok(points)
            })
            .collect()
    }
}

fn inside(q: pin::Quad, crop: [u32; 2]) -> bool {
    q.iter().all(|p| (0..2).all(|i| (0.0..=f64::from(crop[i] - 1)).contains(&p[i])))
}

fn evaluate(samples: &[Sample], crop: [u32; 2], keys: &[pin::Key]) -> Result<Vec<Result<pin::Frame, pin::Loss>>, String> {
    let Some(Sample::Manual(_)) = samples.first() else {
        return Err("Start with four manual points.".into());
    };
    let reference = samples[0].points().ok_or("Missing reference.")?;
    let mut frames = Vec::with_capacity(samples.len());
    let mut start = 0;
    for (i, sample) in samples.iter().enumerate() {
        let Some(measured) = sample.points() else {
            let loss = match *sample {
                Sample::Feature(corner, confidence) if i > start && corner < 4 && (0.0..0.75).contains(&confidence) => {
                    pin::Loss::Feature { corner, confidence }
                }
                Sample::Geometry if i > start => pin::Loss::Geometry,
                Sample::NeedsAnchor if i == start => pin::Loss::NeedsAnchor,
                _ => return Err("Invalid track loss sequence.".into()),
            };
            frames.push(Err(loss));
            start = i + 1;
            continue;
        };
        let evidence = match *sample {
            Sample::Manual(_) if measured.iter().flatten().all(|x| x.fract() == 0.) => [Evidence::Manual; 4],
            Sample::Matched(_, scores) if i > start && scores.iter().all(|v| (0.75..=1.).contains(v)) => {
                scores.map(|confidence| Evidence::Matched { confidence })
            }
            _ => return Err("Expected manual anchors or four matched confidence values.".into()),
        };
        if !inside(measured, crop) {
            return Err("Measurement outside the crop.".into());
        }
        let raw = pin::fit(reference, measured).ok_or("Invalid measured perspective.")?;
        let end = i + samples[i..].iter().take_while(|s| s.points().is_some()).count();
        let span = &keys[keys.partition_point(|k| k.frame < start)..keys.partition_point(|k| k.frame < end)];
        frames.push(correct(reference, measured, evidence, raw, i, span).ok_or(pin::Loss::Correction));
    }
    Ok(frames)
}

fn correct(
    reference: pin::Quad,
    measured: pin::Quad,
    evidence: [Evidence; 4],
    raw: pin::Transform,
    frame: usize,
    span: &[pin::Key],
) -> Option<pin::Frame> {
    let mut corrected = measured;
    for (corner, point) in corrected.iter_mut().enumerate() {
        let mut keys = span.iter().filter(|k| k.corner == corner);
        let Some(mut left) = keys.next() else {
            continue;
        };
        let mut delta = left.offset;
        for right in keys {
            if frame <= left.frame {
                break;
            }
            if frame < right.frame {
                let t = (frame - left.frame) as f64 / (right.frame - left.frame) as f64;
                delta = std::array::from_fn(|j| left.offset[j] * (1. - t) + right.offset[j] * t);
                break;
            }
            left = right;
            delta = left.offset;
        }
        if delta != [0.; 2] {
            let [x, y] = reference[corner];
            *point = raw.placement.map([x + delta[0], y + delta[1]])?;
        }
    }
    Some(pin::Frame { measured, evidence, corrected, transform: pin::fit(reference, corrected)? })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field::tracking::Plane;
    const EXAMPLE: &str = include_str!("../../../examples/track-data/sign.json");
    fn example() -> Track {
        Track::read(EXAMPLE.as_bytes()).unwrap().track().clone()
    }
    fn destination() -> Destination {
        let Source { size, rate, first, .. } = example().source();
        Destination { size, rate, first, available: 3, stabilize: false }
    }
    #[test]
    fn exact_bytes_and_exclusive_save() {
        let input = Track::read(EXAMPLE.as_bytes()).unwrap();
        let bytes = input.track().write().unwrap();
        let compact = Track::read(&bytes).unwrap();
        assert_ne!(input.digest(), compact.digest());
        assert_eq!(input.digest(), crate::package_digest(EXAMPLE.as_bytes()));
        assert_eq!(input.track().pins(destination()), compact.track().pins(destination()));
        let path = std::env::temp_dir().join(format!(
            "craft-track-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        assert_eq!(input.track().save(&path).unwrap(), compact.digest());
        assert_eq!(Track::open(&path).unwrap().digest(), compact.digest());
        fs::write(&path, b"keep").unwrap();
        assert!(input.track().save(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"keep");
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn capture_matches_native_plan_in_reference_space() {
        let mut image = vec![0u8; 64 * 64];
        for (i, v) in image.iter_mut().enumerate() {
            *v = ((i * 31 + i * i * 7) % 193) as u8;
        }
        let plane = || Plane::new(64, 64, &image).unwrap();
        let initial = [[12, 12], [48, 12], [48, 48], [12, 48]];
        let moved = [[10, 10], [51, 12], [49, 50], [12, 49]];
        let solve = pin::Session::start(plane(), initial, 5, || false)
            .unwrap()
            .push(Some(plane()), Some(moved), || false)
            .unwrap()
            .push(Some(plane()), Some(initial), || false)
            .unwrap()
            .finish();
        let keys = [pin::Key { frame: 0, corner: 0, offset: [0., 0.] }, pin::Key { frame: 2, corner: 0, offset: [3.123456789012345, 1.] }];
        let plan = solve.plan(&keys, || false).unwrap();
        let track = Track::capture(example().source(), &solve, &keys).unwrap();
        let input = Track::read(&track.write().unwrap()).unwrap();
        for i in 0..3 {
            assert_eq!(input.track().frame(i).unwrap().unwrap(), *plan.seek(i).unwrap().unwrap());
        }
        assert_eq!(input.track().keys()[1].offset, keys[1].offset);
    }

    #[test]
    fn gaps_require_anchor_and_stop_corrections() {
        let mut data: serde_json::Value = serde_json::from_str(EXAMPLE).unwrap();
        let first = data["frames"][0].clone();
        let matched = data["frames"][1].clone();
        data["frames"] = serde_json::json!([first,{"feature":[2,0.2]},"needs_anchor",matched]);
        data["keys"] = serde_json::json!([[0, 0, ["1", "0"]]]);
        let read = |v: &serde_json::Value| Track::read(&serde_json::to_vec(v).unwrap());
        assert!(read(&data).is_err());
        data["frames"][3] = first;
        let input = read(&data).unwrap();
        let track = input.track();
        assert!(matches!(track.frame(1), Some(Err(pin::Loss::Feature { corner: 2, .. }))));
        assert_eq!(track.frame(2), Some(Err(pin::Loss::NeedsAnchor)));
        let recovered = track.frame(3).unwrap().unwrap();
        assert_eq!(recovered.corrected, recovered.measured);
        assert!(track.pins(Destination { available: 4, ..destination() }).is_err());
        data["keys"][0][0] = 1.into();
        assert!(read(&data).is_err());
    }

    #[test]
    fn map_pixel_centers_and_inverse_motion_only_on_matching_ranges() {
        let track = example();
        let d = destination();
        let pins = track.pins(d).unwrap();
        assert_eq!(pins[0][0], [112.5, 62.5]);
        assert!((pins[1][0][0] - 115.5).abs() < 1e-7);
        let translation = Track::read(EXAMPLE.replace("\"2\"", "\"0\"").as_bytes()).unwrap();
        let stabilized = translation.track().pins(Destination { stabilize: true, ..d }).unwrap();
        assert!((stabilized[1][1][0] - (f64::from(d.size[0]) - 2.)).abs() < 1e-7);
        for bad in [
            Destination { size: [1280, 720], ..d },
            Destination { rate: [24, 1], ..d },
            Destination { first: d.first + 1, ..d },
            Destination { available: 2, ..d },
        ] {
            assert!(track.pins(bad).is_err());
        }
    }

    #[test]
    fn strict_records_limits_and_loss_on_invalid_correction() {
        assert!(Track::read(&vec![b' '; MAX_BYTES + 1]).is_err());
        let mut oversized: serde_json::Value = serde_json::from_str(EXAMPLE).unwrap();
        oversized["frames"] = serde_json::Value::Array(vec![oversized["frames"][0].clone(); MAX_FRAMES + 1]);
        assert!(Track::read(&serde_json::to_vec(&oversized).unwrap()).is_err());
        for invalid in [
            EXAMPLE.replace("craft.track.1", "craft.track.2"),
            EXAMPLE.replacen('{', "{\"schema\":\"craft.track.1\",", 1),
            EXAMPLE.replace("\"origin\"", "\"extra\":1,\"origin\""),
            EXAMPLE.replace("[100,50]", "[4294967295,50]"),
            EXAMPLE.replace("[24000,1001]", "[0,1]"),
            EXAMPLE.replace("[48,12]", "[12,12]"),
            EXAMPLE.replace("[2,0,", "[0,0,"),
            EXAMPLE.replace("\"2\"", "\"NaN\""),
            format!("{EXAMPLE}[]"),
        ] {
            assert!(Track::read(invalid.as_bytes()).is_err(), "{invalid}")
        }
        let invalid = EXAMPLE.replace("\"2\"", "\"60\"");
        let input = Track::read(invalid.as_bytes()).unwrap();
        assert_eq!(input.track().frame(2), Some(Err(pin::Loss::Correction)));
        assert!(input.track().pins(destination()).is_err());
    }
}
