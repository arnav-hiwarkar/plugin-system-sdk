//! Lower named author expressions into the same small field used by all adapters.
//! Editors never link this module or parse source text.

use crate::reference::Reference;
use crate::{
    Settings, Slider,
    glow::MAX_DECLARATION,
    recipe::{Field, Node, PackFile, Recipe},
};
use craft_ext_core::id::ExtensionId;
use serde::{Deserialize, Serialize};

/// Editable source with optional named expressions. Only a validated Recipe can be packed.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    pub schema: String,
    pub id: String,
    pub version: [u32; 3],
    pub api: [u16; 2],
    pub settings: Settings,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<Field>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brushes: Option<PackFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sliders: Vec<Slider>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<Vec<String>>,
}

impl From<Recipe> for Draft {
    fn from(recipe: Recipe) -> Self {
        let Recipe { schema, id, version, api, settings, field, brushes, sliders } = recipe;
        Self { schema, id: id.as_str().into(), version, api, settings, field, brushes, sliders, program: None }
    }
}

impl Draft {
    pub fn starter(operation: Reference, id: &str) -> Result<Self, String> {
        let source = match operation {
            Reference::Mend => include_bytes!("../../../examples/recipes/Dust.json").as_slice(),
            Reference::Formation => include_bytes!("../../../examples/recipes/Helix.json").as_slice(),
            Reference::Pulse => include_bytes!("../../../examples/recipes/Lantern.json").as_slice(),
            Reference::Drift => include_bytes!("../../../examples/recipes/Fireflies.json").as_slice(),
            Reference::Grade => include_bytes!("../../../examples/recipes/Harbor.json").as_slice(),
            Reference::Beacon => include_bytes!("../../../examples/recipes/Pendulum.json").as_slice(),
            Reference::Dialogue => include_bytes!("../../../examples/recipes/Crosstalk.json").as_slice(),
            Reference::Portrait => include_bytes!("../../../examples/recipes/Prism.json").as_slice(),
        };
        let mut draft = Self::read(source)?;
        draft.id = id.into();
        draft.recipe()?;
        Ok(draft)
    }

    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let draft = Self::parse(bytes)?;
        draft.recipe()?;
        Ok(draft)
    }

    fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_DECLARATION {
            return Err("Recipe exceeds 64 KiB.".into());
        }
        serde_json::from_slice(bytes).map_err(|e| format!("Invalid source. {e}"))
    }

    pub fn recipe(&self) -> Result<Recipe, String> {
        self.clone().lower()
    }

    fn lower(self) -> Result<Recipe, String> {
        let Self { schema, id, version, api, settings, field, brushes, sliders, program } = self;
        let id = ExtensionId::new(&id).map_err(|e| e.to_string())?;
        let recipe = Recipe { schema, id, version, api, settings, field, brushes, sliders };
        if let Some(lines) = program {
            return recipe.with_program(&lines);
        }
        recipe.validate()?;
        Ok(recipe)
    }

    /// Retain names and labels when updating a slider. A rejected edit leaves the draft intact.
    pub fn set_default(&mut self, index: usize, value: f32) -> Result<(), String> {
        let recipe = self.recipe()?;
        let mut values: Vec<_> = recipe.controls()?.into_iter().map(|c| c.default).collect();
        *values.get_mut(index).ok_or("Choose an existing control.")? = value;
        let field = recipe.bind_controls(&values)?;
        if let Some(lines) = &mut self.program {
            let slider = &recipe.sliders[index];
            let line = &mut lines[usize::from(slider.node)];
            let (name, _) = line.split_once('=').ok_or("Expected a named slider.")?;
            let next = format!("{} = slider {} {} {} {}", name.trim(), value, slider.min, slider.max, slider.label);
            if next.len() > 256 {
                return Err("Shorten the label or slider name.".into());
            }
            *line = next;
        } else {
            self.field = field;
        }
        Ok(())
    }

    pub fn source(&self) -> Result<Vec<u8>, String> {
        self.recipe()?;
        let mut bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        if bytes.len() > MAX_DECLARATION {
            bytes = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        }
        if bytes.len() > MAX_DECLARATION {
            return Err("Recipe exceeds 64 KiB.".into());
        }
        Ok(bytes)
    }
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
        Draft::parse(bytes)?.lower()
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
        let version = nodes.iter().map(|node| node.version()).max().unwrap_or(1);
        self.field = Some(Field { version, nodes });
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
        ["x", a] => X(get(a)?),
        ["y", a] => Y(get(a)?),
        ["z", a] => Z(get(a)?),
        ["join", a, b, c] => Join(get(a)?, get(b)?, get(c)?),
        ["length", a] => Length(get(a)?),
        ["cos", a] => Cos(get(a)?),
        ["fract", a] => Fract(get(a)?),
        ["floor", a] => Floor(get(a)?),
        ["rotate", a, b] => Rotate(get(a)?, get(b)?),
        ["smooth", a, b, c] => Smooth(get(a)?, get(b)?, get(c)?),
        ["hash", a] => Hash(get(a)?),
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
