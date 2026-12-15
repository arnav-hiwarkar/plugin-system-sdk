//! Lower named author expressions into the same small field used by all adapters.
//! Editors never link this module or parse source text.

use crate::{
    Settings, Slider,
    glow::MAX_DECLARATION,
    recipe::{Field, Node, PackFile, Recipe},
};
use craft_ext_core::id::ExtensionId;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    schema: String,
    id: ExtensionId,
    version: [u32; 3],
    api: [u16; 2],
    settings: Settings,
    field: Option<Field>,
    brushes: Option<PackFile>,
    #[serde(default)]
    sliders: Vec<Slider>,
    program: Option<Vec<String>>,
}

impl Recipe {
    /// Start a new identity from a reference or a validated recipe. No consent is transferred.
    pub fn fork(package: &[u8], id: &str) -> Result<Self, String> {
        use crate::ReviewedPackage;
        let imported = ReviewedPackage::read(package)?;
        let settings = imported.settings().ok_or("Choose a reference or recipe package.")?;
        let mut copy = Self::new(id, [1, 0, 0], settings)?;
        if let ReviewedPackage::Recipe { recipe, .. } = imported {
            let Self { id, field, brushes, sliders, .. } = *recipe;
            if copy.id == id {
                return Err("Give the copy a different package ID.".into());
            }
            copy.field = field;
            copy.brushes = brushes;
            copy.sliders = sliders;
        }
        copy.validate()?;
        Ok(copy)
    }

    /// Accept the portable JSON declaration or a named program. Packing always writes numbered nodes.
    pub fn from_source(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_DECLARATION {
            return Err("Recipe exceeds 64 KiB.".into());
        }
        let Source { schema, id, version, api, settings, field, brushes, sliders, program } =
            serde_json::from_slice(bytes).map_err(|e| format!("Invalid source. {e}"))?;
        let recipe = Self { schema, id, version, api, settings, field, brushes, sliders };
        if let Some(lines) = program {
            return recipe.with_program(&lines);
        }
        recipe.validate()?;
        Ok(recipe)
    }

    /// One assignment per line. The last assignment is the output.
    pub fn with_program(mut self, lines: &[impl AsRef<str>]) -> Result<Self, String> {
        if self.field.is_some() || !self.sliders.is_empty() {
            return Err("Choose either a program or a numbered field with optional sliders.".into());
        }
        if !(1..=craft_field::MAX_NODES).contains(&lines.len()) {
            return Err(format!("Use 1 to {} assignments.", craft_field::MAX_NODES));
        }
        let mut names = Vec::with_capacity(lines.len());
        let mut nodes = Vec::with_capacity(lines.len());
        for (i, line) in lines.iter().enumerate() {
            let (name, node) = assignment(line.as_ref(), &names, &mut self.sliders).map_err(|e| format!("Program line {}. {e}", i + 1))?;
            names.push(name);
            nodes.push(node);
        }
        self.field = Some(Field { version: 1, nodes });
        self.validate()?;
        Ok(self)
    }
}

fn number(s: &str) -> Result<f32, String> {
    s.parse::<f32>().ok().filter(|x| x.abs() <= 65536.0).ok_or_else(|| format!("Expected a finite number within ±65536. Got {s:?}."))
}

fn assignment<'a>(line: &'a str, names: &[&str], sliders: &mut Vec<Slider>) -> Result<(&'a str, Node), String> {
    use Node::*;
    if line.len() > 256 {
        return Err("Keep each assignment within 256 bytes.".into());
    }
    let (name, expression) = line.split_once('=').ok_or("Expected name = operation arguments.")?;
    let name = name.trim();
    if !(1..=32).contains(&name.len()) || !name.as_bytes()[0].is_ascii_alphabetic() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return Err("Use a name starting with a letter and up to 32 ASCII letters, digits or underscores.".into());
    }
    if names.contains(&name) {
        return Err(format!("{name} is already defined."));
    }
    let get = |key: &str| names.iter().position(|n| *n == key).map(|i| i as u8).ok_or_else(|| format!("Define {key:?} on an earlier line."));
    let args: Vec<_> = expression.split_whitespace().collect();
    let node = match args.as_slice() {
        ["source"] => Source,
        ["position"] => Position,
        ["value", v] => Constant([number(v)?; 3]),
        ["vector", x, y, z] => Constant([number(x)?, number(y)?, number(z)?]),
        ["slider", initial, lo, hi, label @ ..] => {
            let value = number(initial)?;
            let (min, max) = (number(lo)?, number(hi)?);
            if min >= max || !(min..=max).contains(&value) {
                return Err("Use slider DEFAULT MIN MAX with an increasing range containing the default.".into());
            }
            sliders.push(Slider {
                label: if label.is_empty() { name.to_string() } else { label.join(" ") },
                node: names.len() as u8,
                axis: None,
                min,
                max,
            });
            Constant([value; 3])
        }
        ["sqrt", a] => Sqrt(get(a)?),
        ["abs", a] => Abs(get(a)?),
        ["normalize", a] => Normalize(get(a)?),
        ["sin", a] => Sin(get(a)?),
        ["add", a, b] => Add(get(a)?, get(b)?),
        ["sub", a, b] => Sub(get(a)?, get(b)?),
        ["mul", a, b] => Mul(get(a)?, get(b)?),
        ["div", a, b] => Div(get(a)?, get(b)?),
        ["min", a, b] => Min(get(a)?, get(b)?),
        ["max", a, b] => Max(get(a)?, get(b)?),
        ["step", a, b] => Step(get(a)?, get(b)?),
        ["dot", a, b] => Dot(get(a)?, get(b)?),
        ["cross", a, b] => Cross(get(a)?, get(b)?),
        ["mix", a, b, w] => Mix(get(a)?, get(b)?, get(w)?),
        _ => return Err(format!("Unknown operation or wrong number of arguments in {expression:?}.")),
    };
    Ok((name, node))
}
