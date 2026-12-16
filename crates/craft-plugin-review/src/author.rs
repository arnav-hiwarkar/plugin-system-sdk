//! Lower named author expressions into the same small field used by all adapters.
//! Editors never link this module or parse source text.

pub mod blocks;
pub mod combine;
pub mod cube;
pub mod curve;
pub mod fragment;
pub mod gradient;
pub mod learn;
mod live;
pub mod mesh;
mod panel;
pub mod portable;
pub mod program;
pub mod sampled;
pub mod spatial;
pub mod templates;
pub mod transition;
mod variations;
use crate::reference::Reference;
use crate::{
    ColorBinding, Settings, Slider,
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colors: Vec<ColorBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lut: Option<crate::recipe::Lut>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variations: Vec<crate::Variation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<crate::recipe::ToolDefaults>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub layout: std::collections::BTreeMap<String, crate::ControlStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub optics: Option<craft_field::optics::Optics>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub simulation: Option<craft_field::motion::Simulation>,
}

impl From<Recipe> for Draft {
    fn from(recipe: Recipe) -> Self {
        let Recipe { schema, id, version, api, settings, field, brushes, sliders, colors, lut, variations, layout, optics, simulation, tool } =
            recipe;
        Self {
            schema,
            id: id.as_str().into(),
            version,
            api,
            settings,
            field,
            brushes,
            sliders,
            colors,
            lut,
            variations,
            layout,
            optics,
            simulation,
            tool,
            program: None,
        }
    }
}

impl Draft {
    /// Set or remove presentation metadata without changing parameter names or numerical bindings.
    pub fn with_style(&self, label: &str, style: crate::ControlStyle) -> Result<Self, String> {
        let mut next = self.clone();
        next.api = crate::recipe::API;
        if style == crate::ControlStyle::default() {
            if !next.recipe()?.sliders.iter().any(|s| s.label == label) {
                return Err("Choose a scalar control in the current program.".into());
            }
            next.layout.remove(label);
        } else {
            next.layout.insert(label.to_owned(), style);
        }
        next.prepare()?.1.pack()?;
        Ok(next)
    }

    pub fn starter(operation: Reference, id: &str) -> Result<Self, String> {
        templates::Template::ALL.iter().find(|t| t.operation == operation).ok_or("No starter for this operation.")?.create(id)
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
        let Self { schema, id, version, api, settings, field, brushes, sliders, colors, lut, variations, layout, optics, simulation, tool, program } =
            self;
        let id = ExtensionId::new(&id).map_err(|e| e.to_string())?;
        let recipe =
            Recipe { schema, id, version, api, settings, field, brushes, sliders, colors, lut, variations, layout, optics, simulation, tool };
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
        values.extend(recipe.colors()?.into_iter().flat_map(|c| c.default));
        let field = recipe.bind_controls(&values)?;
        if let Some(lines) = &mut self.program {
            variations::write_slider(lines, &recipe.sliders[index], value)?;
        } else {
            self.field = field;
        }
        Ok(())
    }

    /// Commit both axes together. A handle from a previous draft cannot edit unrelated controls.
    pub fn set_point(&mut self, point: &crate::ControlPoint, [x, y]: [f32; 2]) -> Result<(), String> {
        let controls = self.recipe()?.controls()?;
        if !crate::Control::points(&controls).contains(point) {
            return Err("Choose a point from this draft.".into());
        }
        let mut next = self.clone();
        next.set_default(point.x, x)?;
        next.set_default(point.y, y)?;
        next.prepare()?;
        *self = next;
        Ok(())
    }

    pub fn set_color(&mut self, index: usize, rgb: [f32; 3]) -> Result<(), String> {
        let recipe = self.recipe()?;
        let binding = recipe.colors.get(index).ok_or("Choose an existing color control.")?;
        if !rgb.iter().all(|c| (0.0..=1.0).contains(c)) {
            return Err("Use RGB channels from 0 to 1.".into());
        }
        if let Some(lines) = &mut self.program {
            variations::write_color(lines, binding, rgb)?;
        } else if let Some(Node::Constant(value)) = self.field.as_mut().and_then(|f| f.nodes.get_mut(usize::from(binding.node))) {
            *value = rgb;
        } else {
            return Err("Missing color constant.".into());
        }
        Ok(())
    }

    pub fn source(&self) -> Result<Vec<u8>, String> {
        self.prepare().map(|(source, _)| source)
    }

    /// Lower once and keep the corresponding editable source alongside the checked recipe.
    pub fn prepare(&self) -> Result<(Vec<u8>, Recipe), String> {
        let recipe = self.recipe()?;
        let mut bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        if bytes.len() > MAX_DECLARATION {
            bytes = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        }
        if bytes.len() > MAX_DECLARATION {
            return Err("Recipe exceeds 64 KiB.".into());
        }
        Ok((bytes, recipe))
    }
}

impl Recipe {
    /// Copy only a validated brush resource from standalone JSON, editable source or a canonical recipe package.
    pub fn brush_source(bytes: &[u8]) -> Result<PackFile, String> {
        if !bytes.starts_with(b"PK") {
            return match PackFile::read(bytes) {
                Ok(pack) => Ok(pack),
                Err(pack_error) => Draft::read(bytes)
                    .map_err(|e| format!("Expected a brush pack or editable recipe. {pack_error:?}. {e}"))?
                    .brushes
                    .ok_or_else(|| "This recipe does not embed a brush pack.".into()),
            };
        }
        if let crate::ReviewedPackage::Recipe { recipe, .. } = crate::ReviewedPackage::read(bytes)?
            && let Some(pack) = recipe.brushes
        {
            return Ok(pack);
        }
        Err("This package does not embed a brush pack.".into())
    }

    /// Bake the defaults exactly as an enabled Grade with unchanged controls would.
    pub fn grade(&self) -> Result<crate::recipe::Grade, String> {
        self.validate()?;
        if self.optics.is_some() {
            return Err("A spatial stack cannot be exported as a color table.".into());
        }
        self.settings.bake_grade(self.field.as_ref(), self.lut.as_ref())
    }

    /// Start a new identity from a reference or a validated recipe. No consent is transferred.
    pub fn fork(package: &[u8], id: &str) -> Result<Self, String> {
        use crate::ReviewedPackage;
        let imported = ReviewedPackage::read(package)?;
        let settings = imported.settings().ok_or("Choose a reference or recipe package.")?;
        let mut copy = Self::new(id, [1, 0, 0], settings)?;
        if let ReviewedPackage::Recipe { recipe, .. } = imported {
            let Self { id, field, brushes, sliders, colors, lut, variations, layout, optics, simulation, tool, .. } = *recipe;
            if copy.id == id {
                return Err("Give the copy a different package ID.".into());
            }
            copy.field = field;
            copy.brushes = brushes;
            copy.sliders = sliders;
            copy.colors = colors;
            copy.lut = lut;
            copy.optics = optics;
            copy.simulation = simulation;
            copy.variations = variations;
            copy.tool = tool;
            copy.layout = layout;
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
        if self.field.is_some() || !self.sliders.is_empty() || !self.colors.is_empty() {
            return Err("Choose either a program or a numbered field with optional sliders.".into());
        }
        if !(1..=craft_field::MAX_NODES).contains(&lines.len()) {
            return Err(format!("Use 1 to {} assignments.", craft_field::MAX_NODES));
        }
        let mut names = Vec::with_capacity(lines.len());
        let mut nodes = Vec::with_capacity(lines.len());
        for (i, line) in lines.iter().enumerate() {
            let (name, node) =
                assignment(line.as_ref(), &names, &mut self.sliders, &mut self.colors).map_err(|e| format!("Program line {}. {e}", i + 1))?;
            names.push(name);
            nodes.push(node);
        }
        let version = if nodes.len() > 64 {
            13
        } else if nodes.len() > 32 {
            12
        } else {
            nodes.iter().map(|node| node.version()).max().unwrap_or(1)
        };
        self.field = Some(Field { version, nodes });
        self.validate()?;
        Ok(self)
    }
}

fn number(s: &str) -> Result<f32, String> {
    s.parse::<f32>().ok().filter(|x| x.abs() <= 65536.0).ok_or_else(|| format!("Expected a finite number within ±65536. Got {s:?}."))
}

fn assignment<'a>(line: &'a str, names: &[&str], sliders: &mut Vec<Slider>, colors: &mut Vec<ColorBinding>) -> Result<(&'a str, Node), String> {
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
        ["color", r, g, b, label @ ..] => {
            colors.push(ColorBinding { label: if label.is_empty() { name.to_string() } else { label.join(" ") }, node: names.len() as u8 });
            Constant([number(r)?, number(g)?, number(b)?])
        }
        ["slider" | "integer" | "toggle" | "choice", initial, rest @ ..] => {
            use crate::ControlKind;
            let value = number(initial)?;
            let (kind, min, max, label) = match (args[0], rest) {
                ("slider" | "integer", [lo, hi, words @ ..]) => {
                    let kind = if args[0] == "slider" { ControlKind::Continuous } else { ControlKind::Integer };
                    (kind, number(lo)?, number(hi)?, words.join(" "))
                }
                ("toggle", words) => (ControlKind::Toggle, 0.0, 1.0, words.join(" ")),
                ("choice", words) => {
                    let text = words.join(" ");
                    let mut parts = text.split('|').map(str::trim);
                    let label = parts.next().unwrap_or_default().to_owned();
                    let options: Vec<_> = parts.map(str::to_owned).collect();
                    let max = options.len() as f32 - 1.0;
                    (ControlKind::Choice(options), 0.0, max, label)
                }
                _ => return Err("Give a numeric control a default, minimum and maximum.".into()),
            };
            if min >= max || !kind.accepts(min, max, value) {
                return Err("Choose a valid default within the control bounds. Choice indices start at zero.".into());
            }
            sliders.push(Slider {
                label: if label.is_empty() { name.to_string() } else { label },
                node: names.len() as u8,
                axis: None,
                min,
                max,
                kind,
            });
            Constant([value; 3])
        }
        _ => blocks::Op::parse(&args, get)?,
    };
    Ok((name, node))
}
