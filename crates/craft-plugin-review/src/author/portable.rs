use super::{
    Draft, Recipe, Settings,
    gradient::{Gradient, GradientInput, Interpolation, Stop},
};

/// Text palette encodings accepted by the offline author tools.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteFormat {
    Gpl,
    Jasc,
}

impl PaletteFormat {
    /// Classify an extension without a leading dot before opening the file.
    pub fn from_extension(extension: &str) -> Result<Self, String> {
        match extension.to_ascii_lowercase().as_str() {
            "gpl" => Ok(Self::Gpl),
            "pal" => Ok(Self::Jasc),
            "wasm" | "wat" | "jsx" | "jsxbin" | "js" | "mjs" => Err(EXECUTABLE.into()),
            _ => Err("Choose a .gpl or JASC-PAL .pal text palette. Use from-cube for a .cube look.".into()),
        }
    }
}

const EXECUTABLE: &str = "WASM modules and JSX scripts cannot be loaded or migrated. Export RGB swatches as .gpl or JASC-PAL .pal data first.";

#[derive(Debug)]
struct Swatch {
    rgb: [u8; 3],
    name: String,
}

/// A validated, ordered palette. Duplicate colors retain independent positions.
#[derive(Debug)]
pub struct Palette {
    swatches: Vec<Swatch>,
}

impl Palette {
    pub const MAX_BYTES: usize = 64 * 1024;
    pub const MAX_COLORS: usize = 256;

    /// Validate all rows, including colors outside the eventual selection.
    pub fn read(format: PaletteFormat, bytes: &[u8]) -> Result<Self, String> {
        if bytes.starts_with(b"\0asm") {
            return Err(EXECUTABLE.into());
        }
        if bytes.len() > Self::MAX_BYTES {
            return Err("Palette exceeds 64 KiB.".into());
        }
        let text = std::str::from_utf8(bytes).map_err(|_| "Use a UTF-8 text palette. Binary .pal files are unsupported.")?;
        let mut lines = text.strip_prefix('\u{feff}').unwrap_or(text).lines().enumerate();
        let header = lines.next().map(|(_, line)| line);
        let declared = match format {
            PaletteFormat::Gpl => {
                if header != Some("GIMP Palette") {
                    return Err("Expected GIMP Palette on the first line of the .gpl file.".into());
                }
                None
            }
            PaletteFormat::Jasc => {
                if header != Some("JASC-PAL") || lines.next().map(|(_, line)| line) != Some("0100") {
                    return Err("Expected a JASC-PAL text file with version 0100.".into());
                }
                let count = lines
                    .next()
                    .filter(|(_, line)| line.len() <= 1024)
                    .and_then(|(_, line)| decimal(line.trim_matches([' ', '\t'])))
                    .filter(|n| (2..=Self::MAX_COLORS).contains(n))
                    .ok_or("Line 3 must declare 2 to 256 colors.")?;
                Some(count)
            }
        };
        let mut swatches = Vec::new();
        let mut named = false;
        let mut columns = false;
        for (index, raw) in lines {
            let line = index + 1;
            if raw.len() > 1024 || raw.chars().any(|c| c.is_control() && c != '\t') {
                return Err(format!("Line {line} exceeds 1024 bytes or contains control characters."));
            }
            let row = raw.trim();
            if format == PaletteFormat::Gpl {
                if row.is_empty() || row.starts_with('#') {
                    continue;
                }
                if swatches.is_empty() {
                    if !named && row.starts_with("Name:") {
                        named = true;
                        continue;
                    }
                    if !columns && let Some(value) = row.strip_prefix("Columns:") {
                        decimal(value.trim()).filter(|n| *n <= Self::MAX_COLORS).ok_or_else(|| format!("Invalid column count on line {line}."))?;
                        columns = true;
                        continue;
                    }
                }
            }
            if swatches.len() >= declared.unwrap_or(Self::MAX_COLORS) {
                return Err(format!("Unexpected extra color on line {line}. Check the count or split the palette at 256 colors."));
            }
            let mut fields = row.split_ascii_whitespace();
            let mut rgb = [0; 3];
            for channel in &mut rgb {
                *channel = fields
                    .next()
                    .and_then(decimal)
                    .and_then(|n| u8::try_from(n).ok())
                    .ok_or_else(|| format!("Line {line} needs three decimal RGB values from 0 to 255."))?;
            }
            if format == PaletteFormat::Jasc && fields.next().is_some() {
                return Err(format!("Line {line} must contain only red, green and blue."));
            }
            let name = fields.collect::<Vec<_>>().join(" ");
            swatches.push(Swatch { rgb, name });
        }
        if let Some(n) = declared
            && n != swatches.len()
        {
            return Err(format!("Expected {n} colors but found {}.", swatches.len()));
        }
        if swatches.len() < 2 {
            return Err("Use at least two colors.".into());
        }
        Ok(Self { swatches })
    }

    pub fn count(&self) -> usize {
        self.swatches.len()
    }

    /// Map two to four one-based indices in the requested order. An empty slice selects every entry.
    pub fn gradient(&self, picks: &[usize], interpolation: Interpolation) -> Result<Gradient, String> {
        let count = if picks.is_empty() { self.count() } else { picks.len() };
        if !(2..=4).contains(&count) {
            return Err(format!("Palette has {} colors. Select two to four swatches in shadow-to-highlight order.", self.count()));
        }
        let mut stops = Vec::with_capacity(count);
        for i in 0..count {
            let index = picks.get(i).copied().unwrap_or(i + 1);
            let color =
                index.checked_sub(1).and_then(|n| self.swatches.get(n)).ok_or_else(|| format!("Select swatches from 1 through {}.", self.count()))?;
            let label = format!("{} {}", i + 1, color.name);
            let label = if crate::controls::label_ok(&label) { label } else { format!("Color {}", i + 1) };
            stops.push(Stop { at: i as f32 / (count - 1) as f32, rgb: color.rgb.map(|c| f32::from(c) / 255.0), label: Some(label) });
        }
        Gradient::new(interpolation, stops)
    }

    /// Build an editable brightness map for the shared Grade operation.
    pub fn draft(&self, id: &str, picks: &[usize], interpolation: Interpolation) -> Result<Draft, String> {
        let gradient = self.gradient(picks, interpolation)?;
        let settings = Settings::Grade { contrast: 1.0, saturation: 1.0, strength: 1.0 };
        let base = Recipe::new(id, [1, 0, 0], settings)?;
        gradient.apply(&Draft::from(base), GradientInput::Automatic)
    }
}

fn decimal(token: &str) -> Option<usize> {
    if token.bytes().all(|b| b.is_ascii_digit()) { token.parse().ok() } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EMBERS: &[u8] = include_bytes!("../../../../examples/portable/Embers.gpl");
    const TIDE: &[u8] = include_bytes!("../../../../examples/portable/Tide.pal");

    #[test]
    fn editable_in_all_grade_destinations_and_recoverable_from_package() {
        let palette = Palette::read(PaletteFormat::Gpl, EMBERS).unwrap();
        for mode in [Interpolation::Linear, Interpolation::Smooth, Interpolation::Nearest] {
            let draft = palette.draft("studio.example.embers", &[], mode).unwrap();
            let recipe = Recipe::from_source(&draft.source().unwrap()).unwrap();
            let destinations = recipe.destinations().unwrap();
            for editor in ["EffectCraft", "FilmCraft", "PhotoCraft"] {
                assert!(destinations.iter().any(|d| d.editor == editor && d.compatible.is_ok()), "{editor}");
            }
            let (gradient, input) = Gradient::extract(&recipe.pack().unwrap()).unwrap();
            assert_eq!(input, GradientInput::Automatic);
            assert_eq!(gradient, palette.gradient(&[], mode).unwrap());
            assert!(gradient.stops()[0].label.as_ref().unwrap().contains("Midnight"));
            assert!(gradient.sample(0.0)[0] < gradient.sample(1.0)[0]);
        }
    }

    #[test]
    fn large_palette_requires_a_choice_and_repeated_colors_edit_independently() {
        let palette = Palette::read(PaletteFormat::Jasc, TIDE).unwrap();
        for bad in [&[][..], &[1], &[0, 1], &[1, 7], &[1, 2, 3, 4, 5]] {
            assert!(palette.gradient(bad, Interpolation::Smooth).is_err());
        }
        let mut draft = palette.draft("studio.example.tide", &[6, 1, 6], Interpolation::Nearest).unwrap();
        let (before, _) = draft.gradient().unwrap();
        assert_eq!(before.stops()[0].rgb, before.stops()[2].rgb);
        assert!(before.sample(0.0)[1] > before.sample(0.5)[1]);
        draft.set_color(0, [0.0; 3]).unwrap();
        let (after, _) = Gradient::extract(&draft.source().unwrap()).unwrap();
        assert_ne!(before.sample(0.0), after.sample(0.0));
        assert_eq!(&before.stops()[1..], &after.stops()[1..]);
    }

    #[test]
    fn text_variants_keep_rgb_and_replace_unusable_names() {
        let palette = Palette::read(PaletteFormat::Gpl, b"\xef\xbb\xbfGIMP Palette\r\n# optional\r\n0\t255 0  [bad]\r\n255 0 0").unwrap();
        let gradient = palette.gradient(&[], Interpolation::Linear).unwrap();
        assert_eq!(gradient.sample(0.5), [0.5, 0.5, 0.0]);
        assert!(gradient.stops().iter().all(|s| s.label.as_ref().is_some_and(|name| !name.contains('['))));
    }

    #[test]
    fn rejects_invalid_rows_even_after_valid_colors() {
        for row in ["-1 2 3", "1 256 2", "1 2", "1 2 3\0", "Name: late", "1 2 3.5"] {
            let mut bytes = EMBERS.to_vec();
            bytes.extend(row.as_bytes());
            assert!(Palette::read(PaletteFormat::Gpl, &bytes).is_err());
        }
        for text in ["0101\n2\n1 2 3\n4 5 6", "0100\n3\n1 2 3\n4 5 6", "0100\n2\n1 2 3\n4 5 6\n7 8 9", "0100\n2\n1 2 3\n4 5 6 7"] {
            assert!(Palette::read(PaletteFormat::Jasc, format!("JASC-PAL\n{text}").as_bytes()).is_err());
        }
        assert!(Palette::read(PaletteFormat::Gpl, TIDE).is_err());
        assert!(Palette::read(PaletteFormat::Jasc, EMBERS).is_err());
        assert!(Palette::read(PaletteFormat::Gpl, b"\0asm").unwrap_err().contains("WASM"));
    }

    #[test]
    fn bounds_both_file_and_color_count() {
        let mut text = format!("GIMP Palette\n{}", "1 2 3\n".repeat(Palette::MAX_COLORS));
        assert!(Palette::read(PaletteFormat::Gpl, text.as_bytes()).is_ok());
        text.push_str("4 5 6\n");
        assert!(Palette::read(PaletteFormat::Gpl, text.as_bytes()).is_err());
        let mut bytes = EMBERS.to_vec();
        bytes.extend(b"#\n".repeat(Palette::MAX_BYTES / 2));
        assert!(Palette::read(PaletteFormat::Gpl, &bytes).is_err());
    }
}
