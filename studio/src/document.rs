use crate::sample;
use craft_plugin_review::{Capabilities, Control, Draft, Review, Status, glow::MAX_PACKAGE_BYTES, recipe::Recipe, reference::Reference};
use rfd::FileDialog;
use std::path::Path;

pub struct Artifact {
    pub status: Status,
    pub controls: Vec<Control>,
    pub colors: Vec<craft_plugin_review::ColorControl>,
    pub brushes: Vec<String>,
    pub permission: &'static str,
    pub source: Vec<u8>,
    package: Vec<u8>,
}

impl Artifact {
    pub fn prepare(draft: &Draft) -> Result<Self, String> {
        let source = draft.source()?;
        let recipe = Recipe::from_source(&source)?;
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
        Ok(Self { source, package, status, controls: offer.controls, colors: offer.colors, permission: offer.permission, brushes })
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
    let Some(path) = FileDialog::new().add_filter("Recipe or package", &["json", "craftplugin"]).pick_file() else { return Ok(None) };
    let bytes = craft_ext::bounded(&path, MAX_PACKAGE_BYTES).map_err(|e| e.to_string())?;
    if extension(&path, "json") {
        return Draft::read(&bytes).map(|draft| Some((draft, true)));
    }
    if !extension(&path, "craftplugin") {
        return Err("Choose a JSON source or Craft package.".into());
    }
    let status = Review::default().import(&bytes)?;
    let id = if status.id == "studio.example.copy" { "studio.example.variant" } else { "studio.example.copy" };
    Ok(Some((Recipe::fork(&bytes, id)?.into(), false)))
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
            TextKind::Source => serde_json::to_string_pretty(draft).map_err(|e| e.to_string())?,
        };
        Ok(Self { kind, text, error: None })
    }

    pub fn read(&self, current: &Draft) -> Result<Draft, String> {
        match self.kind {
            TextKind::Source => Draft::read(self.text.as_bytes()),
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
