//! Explicit local snapshots. No auto-opened paths, media, grants or runtime state.
use super::{Artifact, Draft, Studio};
use crate::presentation::{Editor, Layout};
use rfd::FileDialog;
use std::path::Path;

const SCHEMA: &str = "craft.studio.1";
const WITH_LAYOUT: &str = "craft.studio.2";
const LIMIT: usize = 256 * 1024;
type Position = (bool, bool, usize);
type Snapshot = (String, String, Option<Position>, [u32; 2]);
type WithLayout = (String, String, Position, [u32; 2], String);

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
        if let Some(panel) = panel {
            // Trial values live in the recipe. Never publish a stale copy if a
            // widget and its binding have fallen out of sync.
            if panel.reviewing() || artifact.controls != panel.controls {
                return Err("Finish layout review and check the panel values before saving.".into());
            }
        }
        let source = String::from_utf8(artifact.source).map_err(|e| e.to_string())?;
        let bytes = if let Some(editor) = panel.filter(|p| p.layout != Layout::default()) {
            serde_json::to_vec(&(WITH_LAYOUT, source, editor.position(), bounds, editor.layout.key()))
        } else {
            serde_json::to_vec(&(SCHEMA, source, panel.map(Editor::position), bounds))
        }
        .map_err(|e| e.to_string())?;
        if bytes.len() > LIMIT {
            return Err("Workspace exceeds 256 KiB.".into());
        }
        Ok(bytes)
    }

    fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > LIMIT {
            return Err("Workspace exceeds 256 KiB.".into());
        }
        let (source, position, bounds, layout) = match serde_json::from_slice::<Snapshot>(bytes) {
            Ok((schema, source, position, bounds)) if schema == SCHEMA => (source, position, bounds, Layout::default()),
            _ => {
                let (schema, source, position, bounds, key): WithLayout =
                    serde_json::from_slice(bytes).map_err(|e| format!("Cannot read Studio workspace. {e}"))?;
                if schema != WITH_LAYOUT {
                    return Err("Unknown Studio workspace version.".into());
                }
                (source, Some(position), bounds, Layout::parse(&key)?)
            }
        };
        if !bounds.iter().all(|v| (2..=65536).contains(v)) {
            return Err("Unknown workspace version or invalid selection size.".into());
        }
        let draft = Draft::read(source.as_bytes())?;
        let artifact = Artifact::prepare(&draft)?;
        let mut panel = position.map(|pos| Editor::resume(&draft, &artifact, pos)).transpose()?;
        if let Some(editor) = &mut panel {
            if matches!(draft.settings, craft_plugin_review::Settings::Dialogue { .. }) && layout != Layout::default() {
                return Err("Dialogue has no sample window.".into());
            }
            editor.layout = layout;
        }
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
        Self::write(&path, &bytes)?;
        Ok(Some(format!("Saved workspace to {}. Save source separately for export.", path.display())))
    }

    fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
        if !path.extension().is_some_and(|s| s.eq_ignore_ascii_case("craftstudio")) {
            return Err("Use a new filename ending in .craftstudio.".into());
        }
        craft_ext::publish(path, bytes, false).map_err(|e| e.to_string())?;
        if craft_ext::bounded(path, LIMIT).map_err(|e| e.to_string())? != bytes {
            return Err("Workspace changed during save. Choose a new file and try again.".into());
        }
        Ok(())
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
    fn sample_position_survives_docking_and_never_changes_package_source() {
        let mut original = Workspace::example().unwrap();
        let panel = original.panel.as_mut().unwrap();
        for layout in [Layout::Above, Layout::Beside, Layout::Hidden, Layout::Below] {
            panel.layout = layout;
            let bytes = Workspace::encode(&original.draft, Some(panel), original.bounds).unwrap();
            let restored = Workspace::decode(&bytes).unwrap();
            assert_eq!(restored.draft.source().unwrap(), original.draft.source().unwrap());
            let editor = restored.panel.unwrap();
            assert_eq!(editor.layout, layout);
            assert_eq!(editor.position(), panel.position());
            if layout != Layout::Below {
                let mut snapshot: WithLayout = serde_json::from_slice(&bytes).unwrap();
                snapshot.4 = "unknown".into();
                assert!(Workspace::decode(&serde_json::to_vec(&snapshot).unwrap()).is_err());
            }
        }
    }

    #[test]
    fn trial_values_survive_resize_dock_and_reopen_but_stale_snapshots_fail() {
        use eframe::egui;
        let mut draft = Workspace::example().unwrap().draft;
        let mut panel = Editor::resume(&draft, &Artifact::prepare(&draft).unwrap(), (false, true, 1)).unwrap();
        panel.layout = Layout::Beside;
        draft.set_default(0, 0.375).unwrap();
        assert!(Workspace::encode(&draft, Some(&panel), [800, 600]).is_err());
        panel.controls[0].default = 0.375;
        assert!(panel.dirty());
        let ctx = egui::Context::default();
        ctx.set_embed_viewports(true);
        for width in [960., 380., 960.] {
            let mut output = ctx.run_ui(Default::default(), |ui| {
                ui.set_width(width);
                panel.layout.show(ui, |ui, region| {
                    if region == crate::presentation::Region::Controls {
                        assert!(crate::presentation::defaults(ui, &draft, &panel.controls).unwrap().is_none());
                    }
                });
            });
            output.textures_delta.clear();
        }
        let mut output = ctx.run_ui(Default::default(), |ui| {
            panel.toolbar(ui, &draft).unwrap();
        });
        output.textures_delta.clear();
        assert_eq!(panel.position(), (false, false, 1));
        let bytes = Workspace::encode(&draft, Some(&panel), [800, 600]).unwrap();
        let restored = Workspace::decode(&bytes).unwrap();
        assert_eq!(restored.draft.source().unwrap(), draft.source().unwrap());
        let reopened = restored.panel.unwrap();
        assert_eq!(reopened.controls, panel.controls);
        assert_eq!(reopened.layout, Layout::Beside);
        assert!(!reopened.dirty());
    }

    #[test]
    fn conflicting_save_preserves_the_previous_workspace_and_unsaved_panel() {
        let mut original = Workspace::example().unwrap();
        let bytes = Workspace::encode(&original.draft, original.panel.as_ref(), original.bounds).unwrap();
        let dir = std::env::temp_dir().join(format!(
            "craft-studio-workspace-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("trial.craftstudio");
        Workspace::write(&path, &bytes).unwrap();
        let panel = original.panel.as_mut().unwrap();
        panel.controls[0].style.hint = "Keep this change".into();
        let changed = Workspace::encode(&original.draft, Some(panel), original.bounds).unwrap();
        assert!(Workspace::write(&path, &changed).is_err());
        assert!(panel.dirty());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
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
