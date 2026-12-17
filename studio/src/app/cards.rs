use craft_plugin_review::{
    Review,
    card::{Card, Values},
    glow::MAX_PACKAGE_BYTES,
};
use eframe::egui::{self, Ui};
use rfd::FileDialog;
use std::path::Path;

fn inspect(card: &Card) -> Result<String, String> {
    let mut review = Review::default();
    review.import(&card.pack()?)?;
    let offer = review.card_offer()?;
    if offer.card != *card {
        return Err("The reviewed package differs from this card.".into());
    }
    Ok(offer.status.digest)
}

enum Change {
    Back,
    Load(Box<Card>),
}

pub(super) struct Designer {
    card: Card,
    baseline: Card,
    trial: Option<Values>,
    pending: Option<Change>,
    notice: Option<Result<String, String>>,
}

impl Designer {
    pub(super) fn guest() -> Self {
        Self::new(Card::guest())
    }

    fn new(card: Card) -> Self {
        Self { baseline: card.clone(), card, trial: None, pending: None, notice: None }
    }

    pub(super) fn dirty(&self) -> bool {
        self.card != self.baseline
    }

    fn change(&mut self, change: Change) -> bool {
        match change {
            Change::Back => true,
            Change::Load(card) => {
                *self = Self::new(*card);
                false
            }
        }
    }

    fn save(&mut self, folder: &Path) -> Result<String, String> {
        let receipt = craft_ext::card::save(folder, &self.card)?;
        self.baseline = self.card.clone();
        Ok(receipt)
    }

    fn open(&mut self) -> Option<Change> {
        let path = FileDialog::new().add_filter("Card source", &["json"]).pick_file()?;
        match craft_ext::bounded(&path, MAX_PACKAGE_BYTES).map_err(|e| e.to_string()).and_then(|bytes| Card::read(&bytes)) {
            Ok(card) => Some(Change::Load(Box::new(card))),
            Err(e) => {
                self.notice = Some(Err(format!("Cannot open {}. {e}", path.display())));
                None
            }
        }
    }

    pub(super) fn show(&mut self, ui: &mut Ui) -> bool {
        ui.heading("Card designer");
        if self.pending.is_some() {
            ui.label("Discard unsaved card edits?");
            if ui.button("Keep editing").clicked() {
                self.pending = None;
            }
            if ui.button("Discard card edits").clicked()
                && let Some(change) = self.pending.take()
            {
                return self.change(change);
            }
            return false;
        }
        let change = ui
            .horizontal_wrapped(|ui| {
                if ui.button("Back to recipe").clicked() {
                    return Some(Change::Back);
                }
                if ui.button("New Guest Card").clicked() {
                    return Some(Change::Load(Box::new(Card::guest())));
                }
                if ui.button("Open card JSON…").clicked() {
                    return self.open();
                }
                if self.dirty() {
                    ui.strong("Unsaved card");
                }
                None
            })
            .inner;
        if let Some(change) = change {
            ui.ctx().request_repaint();
            if self.dirty() {
                self.pending = Some(change);
                return false;
            }
            return self.change(change);
        }
        ui.separator();
        ui.columns(2, |columns| {
            let previous = self.card.clone();
            fields(&mut columns[0], &mut self.card);
            if previous != self.card {
                self.notice = None;
            }
            self.preview(&mut columns[1]);
        });
        ui.separator();
        match inspect(&self.card) {
            Err(e) => {
                ui.colored_label(ui.visuals().error_fg_color, format!("Check the card before saving. {e}"));
            }
            Ok(digest) => {
                if ui.button("Save JSON and .craftplugin…").clicked()
                    && let Some(folder) = FileDialog::new().pick_folder()
                {
                    self.notice = Some(self.save(&folder));
                }
                ui.small(format!("SHA-256  {digest}"));
            }
        }
        match &self.notice {
            Some(Ok(message)) => {
                ui.label(message.as_str());
            }
            Some(Err(message)) => {
                ui.colored_label(ui.visuals().error_fg_color, message.as_str());
            }
            None => {}
        }
        false
    }

    fn preview(&mut self, ui: &mut Ui) {
        let card = &self.card;
        ui.strong("Try the controls");
        ui.label(if self.trial.is_some() {
            "Trial active · reset to follow defaults. Only defaults are saved."
        } else {
            "Following defaults · trial changes stay here."
        });
        let mut values = self.trial.clone().unwrap_or_else(|| card.defaults());
        let changed = text(ui, &card.headline.label, &mut values.headline);
        if ui.checkbox(&mut values.badge, card.badge.label.as_str()).changed() || changed {
            self.trial = Some(values.clone());
        }
        if ui.button("Reset to defaults").clicked() {
            self.trial = None;
            values = card.defaults();
        }
        ui.small(format!("{} / {} UTF-8 bytes", values.headline.len(), card.headline.max_bytes));
        match card.validate_values(&values) {
            Ok(()) => {
                ui.group(|ui| {
                    ui.heading(values.headline.as_str());
                    if values.badge {
                        ui.strong("◆ Badge");
                    } else {
                        ui.weak("Badge hidden");
                    }
                });
            }
            Err(e) => {
                ui.colored_label(ui.visuals().error_fg_color, format!("Trial rejected. {e}"));
            }
        }
        ui.label("The editor determines placement, fonts and wrapping.");
        ui.separator();
        ui.strong("Eligible targets · requires craft.card.1");
        ui.label("EffectCraft · an instance with text and a badge switch");
        ui.label("FilmCraft · a graphic with text and visibility controls");
        ui.label("PhotoCraft · a template with text and visibility variables");
        ui.label("Choose both editable targets in the editor. Missing support or an incompatible binding blocks the edit.");
        ui.strong("Review · Off");
        ui.label("After approval the editor can apply headline text and badge visibility once. The card receives no document data. Saving grants no access.");
    }
}

fn text(ui: &mut Ui, label: &str, value: &mut String) -> bool {
    let id = ui.label(label).id;
    ui.add(egui::TextEdit::singleline(value).char_limit(65536).desired_width(ui.available_width())).labelled_by(id).changed()
}

fn fields(ui: &mut Ui, card: &mut Card) {
    ui.strong("Package");
    text(ui, "Title", &mut card.title);
    text(ui, "Package ID", &mut card.id);
    ui.small("Give a new card its own ID. Increase the version for revisions.");
    ui.horizontal_wrapped(|ui| {
        for (label, part) in ["Major", "Minor", "Patch"].into_iter().zip(&mut card.version) {
            let id = ui.label(label).id;
            ui.add(egui::DragValue::new(part)).labelled_by(id);
        }
    });
    ui.separator();
    ui.strong("Published controls");
    ui.label("Keep IDs stable when renaming labels.");
    text(ui, "Headline ID", &mut card.headline.id);
    text(ui, "Headline label", &mut card.headline.label);
    text(ui, "Default text", &mut card.headline.default);
    ui.horizontal(|ui| {
        let id = ui.label("Maximum UTF-8 bytes").id;
        ui.add(egui::DragValue::new(&mut card.headline.max_bytes)).labelled_by(id);
    });
    ui.separator();
    text(ui, "Badge ID", &mut card.badge.id);
    text(ui, "Badge label", &mut card.badge.label);
    ui.checkbox(&mut card.badge.default, "Show badge by default");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn trial_does_not_change_defaults_or_follow_a_new_card() {
        let mut designer = Designer::guest();
        let digest = inspect(&designer.card).unwrap();
        designer.trial = Some(Values { headline: "Trial".into(), badge: !designer.card.badge.default });
        assert!(!designer.dirty());
        assert_eq!(inspect(&designer.card).unwrap(), digest);
        let mut next = Card::guest();
        next.badge.default = !next.badge.default;
        assert!(!designer.change(Change::Load(Box::new(next.clone()))));
        assert!(designer.trial.is_none());
        assert_eq!(designer.card.defaults(), next.defaults());
        assert!(!designer.dirty());
    }

    #[test]
    fn renamed_controls_round_trip_and_failed_save_keeps_edits() {
        let mut designer = Designer::guest();
        let original = designer.card.clone();
        designer.card.headline.label = "Player".into();
        designer.card.badge.label = "Captain".into();
        designer.trial = Some(Values { headline: "Trial".into(), badge: !original.badge.default });
        let folder = std::env::temp_dir().join(format!(
            "craft-studio-card-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        fs::create_dir(&folder).unwrap();
        designer.save(&folder).unwrap();
        assert!(!designer.dirty());
        let json = folder.join(format!("{}.json", original.id));
        let package = folder.join(format!("{}.craftplugin", original.id));
        let offer = craft_ext::card::verify(&json, &package).unwrap();
        assert_eq!(offer.card, designer.card);
        assert_eq!(offer.card.headline.id, original.headline.id);
        assert_eq!(offer.card.badge.id, original.badge.id);
        assert_eq!(offer.card.defaults(), original.defaults());
        designer.card.badge.default = !original.badge.default;
        assert!(designer.save(&folder).is_err());
        assert!(designer.dirty());
        assert_eq!(craft_ext::card::verify(&json, &package).unwrap().card, offer.card);
        fs::remove_file(json).unwrap();
        fs::remove_file(package).unwrap();
        fs::remove_dir(folder).unwrap();
    }
}
