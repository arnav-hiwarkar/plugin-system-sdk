use super::Ui;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Layout {
    #[default]
    Below,
    Above,
    Beside,
    Hidden,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Region {
    Controls,
    Sample,
}

impl Layout {
    const OPTIONS: [(Self, &'static str); 4] =
        [(Self::Below, "Below"), (Self::Above, "Above"), (Self::Beside, "Beside"), (Self::Hidden, "Hide sample")];

    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Below => "below",
            Self::Above => "above",
            Self::Beside => "beside",
            Self::Hidden => "hidden",
        }
    }

    pub(crate) fn parse(key: &str) -> Result<Self, String> {
        Self::OPTIONS.into_iter().find(|(layout, _)| layout.key() == key).map(|(layout, _)| layout).ok_or_else(|| "Unknown preview layout.".into())
    }

    pub(crate) fn choose(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label("Sample position");
            for (layout, label) in Self::OPTIONS {
                ui.selectable_value(self, layout, label);
            }
        });
    }

    pub(crate) fn show(self, ui: &mut Ui, mut draw: impl FnMut(&mut Ui, Region)) {
        use Region::{Controls, Sample};
        let mut region = |ui: &mut Ui, part| {
            ui.push_id(part == Sample, |ui| {
                if part == Sample {
                    ui.strong("Current sample");
                }
                draw(ui, part);
            });
        };
        match self {
            Self::Beside if ui.available_width() >= 760. => {
                ui.columns_const::<2, _>(|[left, right]| {
                    region(left, Controls);
                    region(right, Sample);
                });
            }
            Self::Above => {
                region(ui, Sample);
                ui.separator();
                region(ui, Controls);
            }
            Self::Hidden => region(ui, Controls),
            Self::Below | Self::Beside => {
                if self == Self::Beside {
                    ui.label("Widen the window to show the sample beside the controls.");
                }
                region(ui, Controls);
                ui.separator();
                region(ui, Sample);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui;

    #[test]
    fn narrow_windows_keep_both_regions_and_wide_windows_restore_the_split() {
        use Region::{Controls, Sample};
        let ctx = egui::Context::default();
        for (layout, width) in [(Layout::Beside, 400.), (Layout::Beside, 960.), (Layout::Above, 500.), (Layout::Hidden, 500.)] {
            let mut output = ctx.run_ui(Default::default(), |ui| {
                ui.set_width(width);
                let mut visited = Vec::new();
                layout.show(ui, |ui, part| visited.push((part, ui.label("Content").rect)));
                assert_eq!(visited.iter().filter(|v| v.0 == Controls).count(), 1);
                if layout == Layout::Hidden {
                    assert_eq!(visited.len(), 1);
                    return;
                }
                assert_eq!(visited.len(), 2);
                let [(first, a), (second, b)] = visited[..] else { unreachable!() };
                if layout == Layout::Above {
                    assert_eq!((first, second), (Sample, Controls));
                    assert!(a.bottom() < b.top());
                } else {
                    assert_eq!((first, second), (Controls, Sample));
                    if width > 900. {
                        assert!(a.right() < b.left());
                    } else {
                        assert!(a.bottom() < b.top());
                    }
                }
            });
            output.textures_delta.clear();
        }
    }
}
