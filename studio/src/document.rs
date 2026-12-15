use crate::sample;
use craft_plugin_review::{Capabilities, Control, Draft, Review, Status, glow::MAX_PACKAGE_BYTES, recipe::Recipe, reference::Reference};
use rfd::FileDialog;
use std::path::Path;

pub struct Artifact {
    pub passes: Vec<craft_plugin_review::recipe::optics::Pass>,
    pub status: Status,
    pub destinations: Vec<craft_plugin_review::Destination>,
    pub controls: Vec<Control>,
    pub colors: Vec<craft_plugin_review::ColorControl>,
    pub brushes: Vec<String>,
    pub field: Option<String>,
    pub inputs: Option<craft_plugin_review::recipe::FieldInfo>,
    pub reference: bool,
    pub second_reference: bool,
    pub volume: bool,
    pub budget: Option<craft_plugin_review::PortraitBudget>,
    pub cost: Option<craft_plugin_review::recipe::PlanCost>,
    pub permission: &'static str,
    pub source: Vec<u8>,
    package: Vec<u8>,
}

impl Artifact {
    pub fn prepare(draft: &Draft) -> Result<Self, String> {
        let (source, recipe) = draft.prepare()?;
        let package = recipe.pack()?;
        let mut review = Review::default();
        let status = review.import(&package)?;
        let operation = recipe.settings.operation();
        let offer = review.offer_with(operation, Capabilities::ALL)?;
        let brushes = if matches!(operation, Reference::Portrait | Reference::Mend) || recipe.brushes.is_some() {
            sample::pack(&recipe)?.brushes().iter().map(|b| b.name().to_owned()).collect()
        } else {
            Vec::new()
        };
        Ok(Self {
            passes: crate::passes::bound(&recipe)?,
            source,
            package,
            status,
            inputs: offer.field,
            budget: offer.portrait_budget(),
            cost: recipe.field.as_ref().map(|f| f.plan_cost()).transpose()?,
            destinations: offer.destinations(),
            field: offer.field_summary().map(str::to_owned),
            controls: offer.controls,
            colors: offer.colors,
            permission: offer.permission,
            reference: offer.required.reference,
            second_reference: offer.required.second_reference,
            volume: operation == Reference::Dialogue && offer.required.outputs,
            brushes,
        })
    }

    pub fn save_pair(&self, editor: &str) -> Result<Option<String>, String> {
        let Some(folder) = FileDialog::new().set_title(format!("Save source and package for {editor}")).pick_folder() else { return Ok(None) };
        craft_ext::pair::save(&folder, &self.source, &self.package, editor, true).map(Some).map_err(|e| e.to_string())
    }

    pub fn save(&self, source: bool) -> Result<Option<String>, String> {
        let (suffix, bytes) = if source { ("json", &self.source) } else { ("craftplugin", &self.package) };
        let [a, b, c] = self.status.version;
        let name = format!("{}-{a}.{b}.{c}-{}.{suffix}", self.status.id, self.status.digest.chars().take(10).collect::<String>());
        let Some(path) = FileDialog::new().add_filter("Craft", &[suffix]).set_file_name(name).save_file() else { return Ok(None) };
        if !extension(&path, suffix) {
            return Err(format!("Choose a file ending in .{suffix}."));
        }
        craft_ext::publish(&path, bytes, false).map_err(|e| e.to_string())?;
        Ok(Some(format!("Saved {}", path.display())))
    }
}

fn extension(path: &Path, suffix: &str) -> bool {
    path.extension().and_then(|x| x.to_str()).is_some_and(|ext| ext.eq_ignore_ascii_case(suffix))
}

pub fn open() -> Result<Option<(Draft, bool)>, String> {
    let Some(path) = FileDialog::new().add_filter("Recipe, package or 3D look", &["json", "craftplugin", "cube"]).pick_file() else {
        return Ok(None);
    };
    read(&path).map(Some)
}

pub fn read(path: &Path) -> Result<(Draft, bool), String> {
    if extension(path, "cube") {
        return Draft::from_cube("studio.example.my-look", &cube_bytes(path)?).map(|draft| (draft, false));
    }
    if !extension(path, "json") && !extension(path, "craftplugin") {
        return Err("Choose JSON, a Craft package or a .cube look.".into());
    }
    let bytes = craft_ext::bounded(path, MAX_PACKAGE_BYTES).map_err(|e| e.to_string())?;
    if extension(path, "json") {
        return Draft::read(&bytes).map(|draft| (draft, true));
    }
    let status = Review::default().import(&bytes)?;
    let id = if status.id == "studio.example.copy" { "studio.example.variant" } else { "studio.example.copy" };
    Ok((Recipe::fork(&bytes, id)?.into(), false))
}

pub fn append_optics(draft: &Draft) -> Option<Result<Draft, String>> {
    let path = FileDialog::new().set_title("Append optical passes").add_filter("Optical recipe or package", &["json", "craftplugin"]).pick_file()?;
    Some(
        craft_ext::bounded(&path, MAX_PACKAGE_BYTES)
            .map_err(|e| e.to_string())
            .and_then(|bytes| Draft::donor(&bytes))
            .and_then(|other| draft.append_optics(&other)),
    )
}

fn cube_bytes(path: &Path) -> Result<Vec<u8>, String> {
    if !extension(path, "cube") {
        return Err("Choose a .cube look.".into());
    }
    craft_ext::bounded(path, craft_plugin_review::MAX_CUBE_BYTES).map_err(|e| e.to_string())
}

pub fn sampled(operation: Reference) -> Result<Option<Draft>, String> {
    use craft_plugin_review::SampledCurve;
    let Some(path) = FileDialog::new().add_filter("Sample triples or cube diagonal", &["json", "cube"]).pick_file() else {
        return Ok(None);
    };
    let curve = if extension(&path, "cube") {
        SampledCurve::from_cube(&cube_bytes(&path)?)?
    } else {
        SampledCurve::read(&craft_ext::bounded(&path, SampledCurve::MAX_BYTES).map_err(|e| e.to_string())?)?
    };
    let id = format!("studio.example.sampled-{}", operation.name().to_ascii_lowercase());
    curve.draft(&id, operation).map(Some)
}

pub fn attach_cube(draft: &Draft) -> Result<Option<Draft>, String> {
    let Some(path) = FileDialog::new().add_filter("3D look", &["cube"]).pick_file() else { return Ok(None) };
    draft.with_cube(&cube_bytes(&path)?).map(Some)
}

pub fn export_cube(draft: &Draft) -> Result<Option<String>, String> {
    let recipe = draft.recipe()?;
    let name = format!("{}.cube", recipe.id.as_str());
    let Some(path) = FileDialog::new().add_filter("3D look", &["cube"]).set_file_name(name).save_file() else { return Ok(None) };
    if !extension(&path, "cube") {
        return Err("Choose a filename ending in .cube.".into());
    }
    craft_ext::publish(&path, recipe.grade()?.cube().as_bytes(), false).map_err(|e| e.to_string())?;
    Ok(Some(format!("Saved the complete grade to {}", path.display())))
}

pub fn starter(reference: Reference, controls: bool) -> Result<Draft, String> {
    let id = format!("studio.example.my-{}", reference.name().to_ascii_lowercase());
    if controls { Draft::starter(reference, &id) } else { Ok(Recipe::new(&id, [1, 0, 0], reference.defaults())?.into()) }
}

pub enum TextKind {
    Program,
    Source,
}

pub struct Editor {
    pub kind: TextKind,
    pub text: String,
    pub error: Option<String>,
}

impl Editor {
    pub fn new(draft: &Draft, kind: TextKind) -> Result<Self, String> {
        let text = match kind {
            TextKind::Program => draft.program.as_ref().map(|lines| lines.join("\n")).unwrap_or_default(),
            TextKind::Source => {
                let mut editable = draft.clone();
                editable.lut = None;
                serde_json::to_string_pretty(&editable).map_err(|e| e.to_string())?
            }
        };
        Ok(Self { kind, text, error: None })
    }

    pub fn read(&self, current: &Draft) -> Result<Draft, String> {
        match self.kind {
            TextKind::Source => {
                let mut next = Draft::read(self.text.as_bytes())?;
                if let Some(lut) = &current.lut {
                    if next.lut.is_some() {
                        return Err("Use Replace .cube or detach the current look first.".into());
                    }
                    next.lut = Some(lut.clone());
                    next.prepare()?.1.pack()?;
                }
                Ok(next)
            }
            TextKind::Program => {
                let mut next = current.clone();
                next.api = craft_plugin_review::recipe::API;
                next.program = if self.text.trim().is_empty() {
                    None
                } else {
                    Some(self.text.lines().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned).collect())
                };
                next.source()?;
                Ok(next)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_preserves_editable_source_but_forks_a_package_with_a_fresh_id() {
        let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/recipes");
        for name in ["Aureole", "MicCheck", "Trio", "RippleTime"] {
            let (draft, saved) = read(&examples.join(format!("{name}.json"))).unwrap();
            assert!(saved);
            let package = examples.join(format!("{name}.craftplugin"));
            let art = Artifact::prepare(&draft).unwrap();
            assert_eq!(art.package, std::fs::read(&package).unwrap());
            assert!(!art.status.enabled);
            for editor in art.destinations.iter().filter(|d| d.compatible.is_ok()) {
                let pair = craft_ext::pair::check(&art.source, &art.package, editor.editor).unwrap();
                assert_eq!(art.status, pair.status);
            }
            let (fork, saved) = read(&package).unwrap();
            assert!(!saved);
            let copied = Artifact::prepare(&fork).unwrap();
            assert!(!copied.status.enabled);
            assert_ne!(art.status.id, copied.status.id);
            assert_eq!(art.permission, copied.permission);
        }
    }
}
