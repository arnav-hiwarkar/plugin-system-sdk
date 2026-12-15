use super::{Draft, Recipe, Settings};
use crate::recipe::{API, Lut};

pub const MAX_CUBE_BYTES: usize = 12 * 1024 * 1024;

fn triple(mut words: std::str::SplitAsciiWhitespace<'_>) -> Option<[f32; 3]> {
    let mut rgb = [0.0; 3];
    for value in &mut rgb {
        *value = words.next()?.parse::<f32>().ok()?;
        if !(0.0..=1.0).contains(value) {
            return None;
        }
    }
    words.next().is_none().then_some(rgb)
}

/// Read one red-fastest normalized SDR cube. Only the resampled numbers enter the recipe.
pub fn read_cube(bytes: &[u8]) -> Result<Lut, String> {
    if bytes.len() > MAX_CUBE_BYTES {
        return Err("Choose a cube file up to 12 MiB.".into());
    }
    let source = std::str::from_utf8(bytes).map_err(|_| "Choose a UTF-8 cube file.")?;
    let mut edge = 0usize;
    let mut points = Vec::new();
    let (mut title, mut min, mut max) = (false, false, false);
    for (i, raw) in source.trim_start_matches('\u{feff}').lines().enumerate() {
        let error = |message: &str| format!("Cube line {}. {message}", i + 1);
        if i >= 300_000 || raw.len() > 4096 {
            return Err(error("Keep the file within 300,000 lines of up to 4 KiB each."));
        }
        let line = raw.split_once('#').map_or(raw, |(left, _)| left).trim();
        let mut words = line.split_ascii_whitespace();
        let Some(key) = words.next() else { continue };
        match key {
            "TITLE" if !title && points.is_empty() => {
                let text = line[key.len()..].trim();
                if text.len() < 2 || !text.starts_with('"') || !text.ends_with('"') {
                    return Err(error("Enclose the optional title in quotes."));
                }
                title = true;
            }
            "LUT_3D_SIZE" if edge == 0 => {
                edge = words
                    .next()
                    .and_then(|word| word.parse().ok())
                    .filter(|n| (2..=65).contains(n) && words.next().is_none())
                    .ok_or_else(|| error("Use LUT_3D_SIZE with an edge from 2 to 65."))?;
                points.reserve_exact(edge.pow(3));
            }
            "DOMAIN_MIN" if !min && points.is_empty() && triple(words.clone()) == Some([0.0; 3]) => min = true,
            "DOMAIN_MAX" if !max && points.is_empty() && triple(words.clone()) == Some([1.0; 3]) => max = true,
            _ if key.starts_with(|ch: char| ch.is_ascii_alphabetic()) => {
                return Err(error("Use one LUT_3D_SIZE, an optional title and only 0–1 domain headers before the data."));
            }
            _ if edge == 0 => return Err(error("Declare LUT_3D_SIZE before the first sample.")),
            _ if points.len() == edge.pow(3) => return Err(error("Too many samples for this cube.")),
            _ => points.push(triple(line.split_ascii_whitespace()).ok_or_else(|| error("Expected three finite RGB values from 0 to 1."))?),
        }
    }
    if edge == 0 {
        return Err("Missing LUT_3D_SIZE.".into());
    }
    if points.len() != edge.pow(3) {
        return Err(format!("Expected {} samples for this cube. Found {}.", edge.pow(3), points.len()));
    }
    Lut::from_grid(edge, &points).map_err(str::to_owned)
}

impl Draft {
    /// Make a new full-strength Grade with neutral contrast and saturation.
    pub fn from_cube(id: &str, bytes: &[u8]) -> Result<Self, String> {
        let settings = Settings::Grade { contrast: 1.0, saturation: 1.0, strength: 1.0 };
        Self::from(Recipe::new(id, [1, 0, 0], settings)?).with_cube(bytes)
    }

    /// Return a copy with the embedded table replaced. Preserve program names, controls and other adjustments.
    pub fn with_cube(&self, bytes: &[u8]) -> Result<Self, String> {
        if !matches!(self.settings, Settings::Grade { .. }) {
            return Err("Choose a Grade recipe for a 3D table.".into());
        }
        let mut draft = self.clone();
        draft.lut = Some(read_cube(bytes)?);
        draft.api = API;
        draft.source()?;
        draft.recipe()?.pack()?;
        Ok(draft)
    }
}
