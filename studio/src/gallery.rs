use crate::{
    preview::Preview,
    sample::{self, View},
    widgets,
};
use craft_plugin_review::{Draft, Template, TemplateInfo, reference::Reference};
use eframe::egui::{self, Ui};

pub enum Action {
    Stay,
    Back,
    Use(Draft, bool),
}

#[derive(Default)]
pub struct Gallery {
    query: String,
    showcase: bool,
    editor: Option<&'static str>,
    operation: Option<Reference>,
    results: Vec<&'static TemplateInfo>,
    selection: Option<Selection>,
}

struct Selection {
    info: &'static TemplateInfo,
    draft: Result<Draft, String>,
    brushes: Vec<String>,
    variation: Option<usize>,
    preview: Preview,
    view: View,
}

impl Selection {
    fn create(info: &TemplateInfo, variation: Option<usize>) -> Result<Draft, String> {
        let template = info.template;
        let id = format!("studio.example.my-{}", template.name.to_ascii_lowercase());
        let draft = template.create(&id)?;
        match variation {
            None => Ok(draft),
            Some(i) => draft.use_variation(info.variations.get(i).ok_or("Choose a listed variation.")?),
        }
    }

    fn new(info: &'static TemplateInfo, ctx: &egui::Context) -> Self {
        let mut brushes = Vec::new();
        let draft = Self::create(info, None).and_then(|draft| {
            if matches!(info.template.operation, Reference::Portrait | Reference::Mend) || draft.brushes.is_some() {
                brushes = sample::pack(&draft.recipe()?)?.brushes().iter().map(|b| b.name().to_owned()).collect();
            }
            Ok(draft)
        });
        let mut preview = Preview::new();
        preview.queue(ctx, draft.is_ok());
        Self { info, draft, brushes, preview, variation: None, view: View::default() }
    }

    fn show(&mut self, ui: &mut Ui) -> Action {
        let template = self.info.template;
        ui.heading(template.name);
        if let Some(editor) = template.showcase {
            ui.weak(format!("{editor} showcase"));
        }
        ui.label(template.description);
        let mut change = false;
        if !self.info.variations.is_empty() {
            ui.horizontal_wrapped(|ui| {
                change |= ui.selectable_value(&mut self.variation, None, "Defaults").changed();
                for (i, name) in self.info.variations.iter().enumerate() {
                    change |= ui.selectable_value(&mut self.variation, Some(i), name.as_str()).changed();
                }
            });
        }
        if change {
            self.draft = Self::create(self.info, self.variation);
        }
        match &self.draft {
            Err(e) => {
                ui.colored_label(ui.visuals().error_fg_color, e.as_str());
            }
            Ok(draft) => {
                if ui.button("Use this template").on_hover_text("Open a new draft with this variation as the starting values.").clicked() {
                    return Action::Use(draft.clone(), self.variation.is_none());
                }
                ui.separator();
                ui.small("Generated sample · no project or local media");
                if template.operation == Reference::Dialogue && self.info.required.outputs {
                    change |= widgets::volume_settings(ui, &mut self.view);
                }
                change |= widgets::sample_settings(ui, &mut self.view, template.operation, &self.brushes, self.info.required.object_time);
                if change {
                    self.preview.queue(ui.ctx(), true);
                }
                self.preview.update(ui.ctx(), draft, self.view, None);
                self.preview.show(ui, &mut self.view);
            }
        }
        ui.separator();
        let [major, minor] = self.info.api;
        let operation = template.operation.name();
        if let Some(field) = self.info.field {
            ui.label(format!("{operation} · API {major}.{minor} · {} blocks · {} work units per sample", field.nodes, field.work_per_sample));
        } else {
            ui.label(format!("{operation} · API {major}.{minor} · native settings"));
        }
        if !self.info.controls.is_empty() {
            ui.strong("Package controls");
            ui.label(self.info.controls.join(" · "));
        }
        ui.strong("Review · Off");
        ui.label(self.info.permission);
        for d in &self.info.destinations {
            match &d.compatible {
                Ok(()) => {
                    ui.label(format!("{} · {}", d.editor, d.menu.replace(" → ", " / ")));
                    ui.weak(d.selection);
                }
                Err(e) => {
                    ui.colored_label(ui.visuals().warn_fg_color, format!("{} · {e}", d.editor));
                }
            }
        }
        Action::Stay
    }
}

impl Gallery {
    pub fn open(ctx: &egui::Context, operation: Reference) -> Self {
        let mut gallery = Self::default();
        gallery.refresh(ctx, Some(operation));
        gallery
    }

    fn refresh(&mut self, ctx: &egui::Context, prefer: Option<Reference>) {
        self.results = Template::search(&self.query, self.editor)
            .filter(|info| !self.showcase || info.template.featured_for(self.editor))
            .filter(|info| self.operation.is_none_or(|op| info.template.operation == op))
            .collect();
        if self.selection.as_ref().is_some_and(|s| self.results.iter().any(|card| card.template.name == s.info.template.name)) {
            return;
        }
        self.selection = self
            .results
            .iter()
            .find(|card| Some(card.template.operation) == prefer)
            .or_else(|| self.results.first())
            .map(|&card| Selection::new(card, ctx));
    }

    pub fn show(&mut self, ui: &mut Ui) -> Action {
        let mut changed = false;
        let mut close = false;
        ui.horizontal_wrapped(|ui| {
            close = ui.button("Back to draft").clicked();
            ui.heading("Templates");
            changed |= ui
                .toggle_value(&mut self.showcase, "Showcase")
                .on_hover_text("Ten featured examples per editor. Turn off to see all compatible templates.")
                .changed();
            changed |= ui
                .add(egui::TextEdit::singleline(&mut self.query).hint_text("Search by name, control or block").char_limit(128).desired_width(260.0))
                .changed();
            if ui.button("Clear filters").clicked() {
                self.query.clear();
                self.showcase = false;
                self.editor = None;
                self.operation = None;
                changed = true;
            }
        });
        if close {
            return Action::Back;
        }
        ui.horizontal_wrapped(|ui| {
            changed |= ui.selectable_value(&mut self.editor, None, "All editors").changed();
            for editor in ["EffectCraft", "FilmCraft", "PhotoCraft"] {
                changed |= ui.selectable_value(&mut self.editor, Some(editor), editor).changed();
            }
            egui::ComboBox::from_id_salt("gallery-operation").selected_text(self.operation.map_or("All operations", Reference::name)).show_ui(
                ui,
                |ui| {
                    changed |= ui.selectable_value(&mut self.operation, None, "All operations").changed();
                    for &op in Reference::ALL {
                        changed |= ui.selectable_value(&mut self.operation, Some(op), op.name()).changed();
                    }
                },
            );
        });
        if changed {
            self.refresh(ui.ctx(), None);
        }
        if let Some(e) = Template::index().iter().find_map(|item| item.as_ref().err()) {
            ui.colored_label(ui.visuals().warn_fg_color, format!("Template unavailable · {e}"));
        }
        ui.separator();
        if self.results.is_empty() {
            ui.label("No matching templates. Clear a filter or search for a control such as Depth.");
            return Action::Stay;
        }
        let mut action = Action::Stay;
        ui.columns(2, |cols| {
            cols[0].label(format!("{} templates", self.results.len()));
            let mut list = egui::ScrollArea::vertical().id_salt("template-list");
            if changed {
                list = list.vertical_scroll_offset(0.0);
            }
            list.show(&mut cols[0], |ui| {
                for &info in &self.results {
                    let t = info.template;
                    let selected = self.selection.as_ref().is_some_and(|s| s.info.template.name == t.name);
                    let mut label = format!("{} · {}", t.name, t.operation.name());
                    if self.showcase
                        && self.editor.is_none()
                        && let Some(editor) = t.showcase
                    {
                        label.push_str(" · ");
                        label.push_str(editor);
                    }
                    if ui.selectable_label(selected, label).on_hover_text(t.description).clicked() && !selected {
                        self.selection = Some(Selection::new(info, ui.ctx()));
                    }
                }
            });
            if let Some(selection) = &mut self.selection {
                egui::ScrollArea::vertical().id_salt(("template-sample", selection.info.template.name)).show(&mut cols[1], |ui| {
                    action = selection.show(ui);
                });
            }
        });
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn showcase_switches_editor_and_clears_filtered_previews() {
        let ctx = egui::Context::default();
        let mut gallery = Gallery { showcase: true, ..Default::default() };
        for editor in ["PhotoCraft", "EffectCraft", "FilmCraft"] {
            gallery.editor = Some(editor);
            gallery.refresh(&ctx, None);
            assert_eq!(gallery.results.len(), 10);
            let selected = gallery.selection.as_ref().unwrap();
            assert_eq!(selected.info.template.showcase, Some(editor));
            assert!(selected.draft.is_ok());
        }
        gallery.query = "HoneyAnamorph".into();
        gallery.refresh(&ctx, None);
        assert!(gallery.selection.is_none());
        gallery.showcase = false;
        gallery.refresh(&ctx, None);
        assert_eq!(gallery.selection.as_ref().unwrap().info.template.name, "HoneyAnamorph");
    }
}
