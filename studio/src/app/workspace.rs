//! Explicit local snapshots. No auto-opened paths, media, grants or runtime state.
use super::{Artifact, Draft, Studio};
use crate::presentation::Editor;
use rfd::FileDialog;
use std::path::Path;

const SCHEMA: &str = "craft.studio.1";
const LIMIT: usize = 256 * 1024;
type Snapshot = (String, String, Option<(bool, bool, usize)>, [u32; 2]);

pub(super) struct Workspace {
    pub draft: Draft,
    pub panel: Option<Editor>,
    pub bounds: [u32; 2],
}

impl Workspace {
    pub fn example() -> Result<Self, String> {
        let draft = Draft::read(include_bytes!("../../../examples/recipes/Chromapath.json"))?;
        let panel = Editor::for_preview(&draft, &Artifact::prepare(&draft)?)?;
        Ok(Self { draft, panel: Some(panel), bounds: [1920, 1080] })
    }

    fn encode(draft: &Draft, panel: Option<&Editor>, bounds: [u32; 2]) -> Result<Vec<u8>, String> {
        let candidate = panel.map(|p| p.candidate(draft, &p.controls)).transpose()?;
        let artifact = Artifact::prepare(candidate.as_ref().unwrap_or(draft))?;
        let source = String::from_utf8(artifact.source).map_err(|e| e.to_string())?;
        let snapshot: Snapshot = (SCHEMA.into(), source, panel.map(Editor::position), bounds);
        let bytes = serde_json::to_vec(&snapshot).map_err(|e| e.to_string())?;
        if bytes.len() > LIMIT {
            return Err("Workspace exceeds 256 KiB.".into());
        }
        Ok(bytes)
    }

    fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > LIMIT {
            return Err("Workspace exceeds 256 KiB.".into());
        }
        let (schema, source, position, bounds): Snapshot = serde_json::from_slice(bytes).map_err(|e| format!("Cannot read Studio workspace. {e}"))?;
        if schema != SCHEMA || !bounds.iter().all(|v| (2..=65536).contains(v)) {
            return Err("Unknown workspace version or invalid selection size.".into());
        }
        let draft = Draft::read(source.as_bytes())?;
        let artifact = Artifact::prepare(&draft)?;
        let panel = position.map(|pos| Editor::resume(&draft, &artifact, pos)).transpose()?;
        Ok(Self { draft, panel, bounds })
    }

    pub fn read(path: &Path) -> Result<Self, String> {
        Self::decode(&craft_ext::bounded(path, LIMIT).map_err(|e| e.to_string())?)
    }

    pub fn open() -> Result<Option<Self>, String> {
        FileDialog::new().add_filter("Studio workspace", &["craftstudio"]).pick_file().as_deref().map(Self::read).transpose()
    }

    pub fn save(studio: &Studio) -> Result<Option<String>, String> {
        let bytes = Self::encode(&studio.draft, studio.presentation.as_ref(), studio.bounds)?;
        let Some(path) = FileDialog::new().add_filter("Studio workspace", &["craftstudio"]).set_file_name("Workspace.craftstudio").save_file() else {
            return Ok(None);
        };
        if !path.extension().is_some_and(|s| s.eq_ignore_ascii_case("craftstudio")) {
            return Err("Use a new filename ending in .craftstudio.".into());
        }
        craft_ext::publish(&path, &bytes, false).map_err(|e| e.to_string())?;
        Ok(Some(format!("Saved workspace to {}. Save source separately for export.", path.display())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn workspace_restores_panel_edits_as_a_fresh_baseline() {
        let mut original = Workspace::example().unwrap();
        let panel = original.panel.as_mut().unwrap();
        panel.controls[0].style.group = "Highlights".into();
        let mut position = panel.position();
        position.0 = true;
        position.1 = true;
        position.2 = 2;
        let bytes = Workspace::encode(&original.draft, Some(panel), [768, 512]).unwrap();
        let (schema, source, _, bounds): Snapshot = serde_json::from_slice(&bytes).unwrap();
        let bytes = serde_json::to_vec(&(schema, source, Some(position), bounds)).unwrap();
        let restored = Workspace::decode(&bytes).unwrap();
        assert_eq!(restored.bounds, [768, 512]);
        let editor = restored.panel.unwrap();
        assert_eq!(editor.position(), position);
        assert_eq!(editor.original.layout["First X"].group, "Highlights");
        assert_ne!(editor.original.layout, original.draft.layout);
        assert_eq!(editor.original.program, original.draft.program);
    }

    #[test]
    fn malformed_workspace_cannot_select_a_missing_binding_or_invalid_bounds() {
        let original = Workspace::example().unwrap();
        let source = String::from_utf8(original.draft.source().unwrap()).unwrap();
        for (schema, index, bounds) in [(SCHEMA, usize::MAX, [80, 80]), (SCHEMA, 0, [0, 80]), ("future", 0, [80, 80])] {
            let snapshot: Snapshot = (schema.into(), source.clone(), Some((true, false, index)), bounds);
            assert!(Workspace::decode(&serde_json::to_vec(&snapshot).unwrap()).is_err());
        }
        assert!(Workspace::decode(&vec![0; LIMIT + 1]).is_err());
    }
}
