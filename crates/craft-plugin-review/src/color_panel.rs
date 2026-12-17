//! Exact channel entry alongside the host's normal color picker.

/// Draw one reviewed RGB binding, or all colors of an offer. The optional
/// native picker takes (ui, normalized RGB, label ID) and reports a change.
#[macro_export]
macro_rules! color_panel {
    (@picker) => {
        |ui: &mut egui::Ui, value: &mut [f32; 3], label: egui::Id| {
            $crate::ColorControl::edit(value, |rgb| ui.color_edit_button_srgb(rgb).labelled_by(label).changed())
        }
    };
    (@one $ui:expr, $id:expr, $color:expr, $value:expr, $default:expr $(,)?) => {
        $crate::color_panel!(@row $ui, $id, $color, $value, $default, $crate::color_panel!(@picker))
    };
    (@row $ui:expr, $id:expr, $color:expr, $value:expr, $default:expr, $picker:expr $(,)?) => {{
        fn edit_rgb(
            ui: &mut egui::Ui, color: &$crate::ColorControl, values: &mut [f32; 3], default: Option<[f32; 3]>,
            picker: impl FnOnce(&mut egui::Ui, &mut [f32; 3], egui::Id) -> bool,
        ) -> bool {
            let before = *values;
            ui.horizontal_wrapped(|ui| {
                let label = ui.label(color.label.as_str());
                let mut chosen = before;
                if picker(ui, &mut chosen, label.id) && chosen.iter().all(|v| (0.0..=1.0).contains(v)) {
                    *values = chosen;
                }
                if let Some(reset) = default
                    && ui.add_enabled(*values != reset, egui::Button::new(format!("Reset {}", color.label))).clicked()
                {
                    *values = reset;
                }
            });
            egui::CollapsingHeader::new(format!("{} · RGB values", color.label)).id_salt("channels").show(ui, |ui| {
                ui.small("Enter each channel from 0 to 1.");
                for (channel, value) in ["Red", "Green", "Blue"].into_iter().zip(values.iter_mut()) {
                    ui.horizontal_wrapped(|ui| {
                        let label = ui.label(format!("{} {channel}", color.label));
                        // Keep untouched channels at the author's full precision on repaint.
                        let mut next = *value;
                        if ui.add(egui::DragValue::new(&mut next).speed(0.001).range(0.0..=1.0).max_decimals(9))
                            .labelled_by(label.id).changed() && (0.0..=1.0).contains(&next)
                        {
                            *value = next;
                        }
                    });
                }
            });
            before != *values
        }
        let color: &$crate::ColorControl = $color;
        let id = ("rgb binding", $id, &color.label);
        $ui.push_id(id, |ui| edit_rgb(ui, color, $value, $default, $picker)).inner
    }};
    ($ui:expr, $offer:expr, $values:expr $(,)?) => {
        $crate::color_panel!($ui, $offer, $values, $crate::color_panel!(@picker))
    };
    ($ui:expr, $offer:expr, $values:expr, $picker:expr $(,)?) => {{
        fn colors(
            ui: &mut egui::Ui, offer: &$crate::Offer, values: &mut [f32],
            mut picker: impl FnMut(&mut egui::Ui, &mut [f32; 3], egui::Id) -> bool,
        ) -> bool {
            let mut changed = false;
            if values.len() == offer.controls.len() + 3 * offer.colors.len() {
                let triples = values[offer.controls.len()..].as_chunks_mut::<3>().0;
                for (index, (color, value)) in offer.colors.iter().zip(triples).enumerate() {
                    changed |= $crate::color_panel!(@row ui, (&offer.status.digest, index), color, value, Some(color.default), &mut picker);
                }
            } else if !offer.colors.is_empty() {
                ui.label("Reload the package to restore its RGB controls.");
            }
            changed
        }
        colors($ui, $offer, $values, $picker)
    }};
}
