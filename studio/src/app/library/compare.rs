use craft_plugin_review::{
    glow::MAX_PACKAGE_BYTES,
    library::Entry,
    update::{self, Report},
};
use eframe::egui::{self, Ui};
use std::path::PathBuf;

#[cfg(test)]
mod tests;

pub(super) struct Summary {
    headline: String,
    lines: Vec<String>,
}

impl Summary {
    fn new(report: Report) -> Self {
        let version = if report.prior.version == report.candidate.version { "Same version" } else { "Version changed" };
        let digest = if report.prior.digest == report.candidate.digest { "Same SHA-256" } else { "SHA-256 changed" };
        let access = report.entries.iter().filter(|entry| entry.permission_changed).count();
        let losses: usize = report.entries.iter().map(|entry| entry.regressions.len()).sum();
        let identity = if report.identity_changed { "Different package IDs" } else { "Same package ID" };
        let headline = format!("{identity} · {version} · {digest}\nEntries with access changes: {access} · Host regressions: {losses}");
        let mut lines = report.lines();
        for entry in &report.entries {
            let Some(old) = &entry.prior else { continue };
            for (&name, &level) in old.contract.required() {
                let next = entry.candidate.as_ref().and_then(|d| d.contract.required().get(name));
                let id = &old.status.id;
                match next {
                    None => lines.push(format!("{id} · Removed requirement · {name} v{level}")),
                    Some(&lower) if lower < level => lines.push(format!("{id} · Lower requirement · {name} v{level} → v{lower}")),
                    _ => {}
                }
            }
        }
        Self { headline, lines }
    }
}

fn checked_report(entry: &Entry, prior: &[u8], candidate: &[u8]) -> Result<Report, String> {
    let report = update::compare(prior, candidate)?;
    let expected = entry.suite.as_ref().map_or(&entry.descriptor.status.digest, |suite| &suite.digest);
    if &report.prior.digest != expected {
        return Err("The prior package changed. Refresh the library and inspect it again.".into());
    }
    Ok(report)
}

fn choose(entry: &Entry, pick: impl FnOnce() -> Option<PathBuf>) -> Result<Option<Summary>, String> {
    entry.read()?;
    let selection = pick();
    let member = entry.read()?;
    let Some(path) = selection else {
        return Ok(None);
    };
    let prior = if entry.suite.is_some() {
        craft_ext::bounded(&entry.path, MAX_PACKAGE_BYTES).map_err(|_| "Cannot read the prior suite. Refresh the library.")?
    } else {
        member
    };
    let candidate = craft_ext::bounded(&path, MAX_PACKAGE_BYTES)
        .map_err(|_| format!("Choose a readable, regular candidate package up to {MAX_PACKAGE_BYTES} bytes."))?;
    checked_report(entry, &prior, &candidate).map(Summary::new).map(Some)
}

fn line(ui: &mut Ui, value: &str, focus: bool) {
    let response = ui.add(egui::Label::new(value).wrap().selectable(false).sense(egui::Sense::focusable_noninteractive()));
    if focus {
        response.request_focus();
    }
    if response.has_focus() {
        ui.painter().rect_stroke(response.rect, ui.visuals().widgets.active.corner_radius, ui.visuals().selection.stroke, egui::StrokeKind::Outside);
        if response.gained_focus() || focus {
            response.scroll_to_me(None);
        }
    }
}

pub(super) fn panel(ui: &mut Ui, entry: &Entry, result: &mut Option<Result<Summary, String>>) {
    if let Some(suite) = &entry.suite {
        ui.label(format!("Compare the entire suite · {}", suite.id));
    }
    let button = ui.button("Compare version…");
    let clicked = button.clicked();
    if clicked {
        *result = choose(entry, || {
            rfd::FileDialog::new().set_title("Choose a candidate package or suite").add_filter("Craft package", &["craftplugin"]).pick_file()
        })
        .transpose();
        if result.is_none() {
            button.request_focus();
        }
        ui.ctx().request_repaint();
    }
    match result {
        Some(Ok(summary)) => {
            ui.heading("Advisory comparison");
            line(ui, &summary.headline, clicked);
            for text in &summary.lines {
                line(ui, text, false);
            }
        }
        Some(Err(reason)) => line(ui, &format!("Comparison unavailable · {reason}"), clicked),
        None => return,
    }
    ui.separator();
    ui.strong("Inspected entry");
}
