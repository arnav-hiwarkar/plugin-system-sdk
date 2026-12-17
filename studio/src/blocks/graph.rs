//! A second view of the block workspace. Node indices belong to one edit only.
use super::port_names;
use craft_plugin_review::{Block, Draft, Op, recipe::PlanCost, reference::Reference};
use eframe::egui::{self, Align2, Rect, Sense, Stroke, Ui, pos2, vec2};

#[derive(Default)]
pub(super) struct Panel {
    armed: Option<usize>,
    rejection: Option<String>,
    cost: Option<PlanCost>,
    center: bool,
}

// The field VM carries triples, including broadcast scalars. Outputs bundles
// three triples for the adapter and has no connectable result.
fn output(op: Op) -> &'static str {
    match op {
        Op::Outputs => "terminal",
        Op::Value | Op::Slider | Op::X | Op::Y | Op::Z | Op::Dot | Op::Length | Op::Distance | Op::Segment | Op::BoxDistance => "scalar ×3",
        Op::Color => "RGB",
        _ => "vec3",
    }
}

fn connect(blocks: &mut [Block], source: usize, dest: usize, port: usize) -> Result<bool, String> {
    let from = blocks.get(source).ok_or("Missing source node.")?;
    let to = blocks.get(dest).ok_or("Missing destination node.")?;
    if blocks.len() > Block::LIMIT || port >= to.op.ports().len() {
        return Err("Choose an existing input within the block limit.".into());
    }
    if from.op == Op::Outputs {
        return Err("The output bundle is terminal.".into());
    }
    if source >= dest {
        return Err("Connect an earlier node. Move independent nodes with Earlier or Later first.".into());
    }
    let slot = &mut blocks[dest].inputs[port];
    let changed = usize::from(*slot) != source;
    *slot = source as u8;
    Ok(changed)
}

impl Panel {
    pub(super) fn predict(&mut self, full: Option<&Draft>) {
        self.armed = None;
        self.rejection = None;
        self.center = true;
        self.cost = full.and_then(|d| d.recipe().ok()?.field?.plan_cost().ok());
    }

    pub(super) fn show(&mut self, ui: &mut Ui, blocks: &mut [Block], selected: &mut usize, target: Reference) -> bool {
        ui.label(format!("Expanded program · {} / {} nodes · {} free", blocks.len(), Block::LIMIT, Block::LIMIT.saturating_sub(blocks.len())));
        if blocks.is_empty() {
            ui.weak("Add block to start with the adapter input.");
            return false;
        }
        if blocks.len() > Block::LIMIT
            || *selected >= blocks.len()
            || blocks
                .iter()
                .enumerate()
                .any(|(i, b)| (b.op == Op::Outputs && i + 1 != blocks.len()) || b.inputs[..b.op.ports().len()].iter().any(|&r| usize::from(r) >= i))
        {
            ui.colored_label(ui.visuals().error_fg_color, "Invalid node order or missing input. Cancel and reopen the program.");
            return false;
        }
        if let Some(c) = self.cost {
            ui.weak(format!(
                "Full graph at defaults · {} registers · {} B scratch · {} per sample · {} unused · {} shared",
                c.registers, c.scratch_bytes, c.per_lane, c.unused, c.shared
            ));
        } else {
            ui.weak("CPU estimate unavailable until the full program validates.");
        }
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("graph-jump").selected_text(format!("{} · {}", *selected + 1, blocks[*selected].name)).show_ui(ui, |ui| {
                for (i, b) in blocks.iter().enumerate() {
                    if ui.selectable_value(selected, i, format!("{} · {} · {}", i + 1, b.name, b.op.name())).clicked() {
                        self.center = true;
                    }
                }
            });
            if ui.button("Find output").clicked() {
                *selected = blocks.len() - 1;
                self.center = true;
            }
        });
        if let Some(i) = self.armed {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("{} → click a later input", blocks[i].name));
                if ui.button("Stop wiring").clicked() {
                    self.armed = None;
                    self.rejection = None;
                }
            });
        } else {
            ui.weak("Click a card to edit. Click its right dot, then an input on a later card. All inputs accept triples.");
        }
        if let Some(e) = &self.rejection {
            ui.colored_label(ui.visuals().warn_fg_color, e);
        }

        let mut depth = Vec::<usize>::with_capacity(blocks.len());
        let mut rows = [0usize; Block::LIMIT];
        let mut offsets = Vec::with_capacity(blocks.len());
        let line = ui.text_style_height(&egui::TextStyle::Small).max(16.0) + 4.0;
        let size = vec2(line * 8.5, line * 5.0);
        for b in blocks.iter() {
            let d = b.inputs[..b.op.ports().len()].iter().map(|&r| depth[usize::from(r)] + 1).max().unwrap_or(0);
            depth.push(d);
            offsets.push(vec2(12.0 + d as f32 * (size.x + 46.0), 8.0 + rows[d] as f32 * (size.y + 14.0)));
            rows[d] += 1;
        }
        let extent = offsets.iter().fold(egui::Vec2::ZERO, |v, p| v.max(*p)) + size + vec2(12.0, 8.0);
        let mut wire = None;
        egui::ScrollArea::both().id_salt("graph-map").max_height(310.0).auto_shrink([false, true]).show(ui, |ui| {
            let (area, _) = ui.allocate_exact_size(extent, Sense::hover());
            let card = |i: usize| Rect::from_min_size(area.min + offsets[i], size);
            let outlet = |i| pos2(card(i).right(), card(i).top() + line * 1.5);
            let inlet = |i, p: usize| pos2(card(i).left(), card(i).top() + line * (2.5 + p as f32));
            if std::mem::take(&mut self.center) {
                ui.scroll_to_rect(card(*selected), Some(egui::Align::Center));
            }
            let accent = ui.visuals().selection.stroke.color;
            let ink = ui.visuals().text_color();
            let dim = ui.visuals().weak_text_color();
            let font = egui::TextStyle::Small.resolve(ui.style());
            let painter = ui.painter().clone();
            for (i, b) in blocks.iter().enumerate() {
                for (p, &r) in b.inputs[..b.op.ports().len()].iter().enumerate() {
                    let src = usize::from(r);
                    let stroke = if i == *selected || src == *selected { Stroke::new(2.0, accent) } else { Stroke::new(1.0, dim) };
                    let a = outlet(src);
                    let z = inlet(i, p);
                    let bend = vec2(16.0, 0.0);
                    painter.line_segment([a, a + bend], stroke);
                    painter.line_segment([a + bend, z - bend], stroke);
                    painter.line_segment([z - bend, z], stroke);
                }
            }
            for (i, b) in blocks.iter().enumerate() {
                let rect = card(i);
                if !ui.is_rect_visible(rect.expand(10.0)) {
                    continue;
                }
                let id = ui.id().with(("graph-node", i));
                let header = Rect::from_min_size(rect.min, vec2(size.x - 12.0, line * 2.0));
                let response = ui.interact(header, id, Sense::click()).on_hover_text(format!("{} · {}", b.name, b.op.help()));
                if response.clicked() {
                    *selected = i;
                }
                let bg = if *selected == i { ui.visuals().selection.bg_fill } else { ui.visuals().widgets.inactive.bg_fill };
                painter.rect_filled(rect, 5.0, bg);
                let text = painter.with_clip_rect(painter.clip_rect().intersect(rect.shrink2(vec2(9.0, 0.0))));
                let label = |row: usize, title: String| {
                    text.text(rect.min + vec2(10.0, line * (row as f32 + 0.5)), Align2::LEFT_CENTER, title, font.clone(), ink);
                };
                let end = if i + 1 == blocks.len() { "OUT " } else { "" };
                label(0, format!("{end}{} · {}", i + 1, b.name));
                label(1, format!("{} · {}", b.op.name(), output(b.op)));
                if b.op != Op::Outputs {
                    let dot = outlet(i);
                    let socket = ui
                        .interact(Rect::from_center_size(dot, vec2(22.0, 22.0)), id.with("out"), Sense::click())
                        .on_hover_text("Start a connection");
                    if socket.clicked() {
                        self.armed = Some(i);
                        self.rejection = None;
                    }
                    painter.circle_filled(
                        dot,
                        if self.armed == Some(i) { 8.0 } else { 5.0 },
                        if socket.hovered() || self.armed == Some(i) { accent } else { ink },
                    );
                }
                for (p, name) in port_names(b.op, target).iter().enumerate() {
                    let dot = inlet(i, p);
                    let hit = Rect::from_min_size(dot - vec2(10.0, line / 2.0), vec2(size.x + 10.0, line));
                    let src = usize::from(b.inputs[p]);
                    let socket = ui.interact(hit, id.with(p), Sense::click()).on_hover_text(format!(
                        "{name} ← {} · {}",
                        blocks[src].name,
                        output(blocks[src].op)
                    ));
                    if socket.clicked() {
                        if let Some(from) = self.armed {
                            wire = Some((from, i, p));
                        } else {
                            *selected = src;
                            self.center = true;
                        }
                    }
                    painter.circle_filled(dot, 5.0, if socket.hovered() || self.armed.is_some_and(|s| s < i) { accent } else { ink });
                    label(p + 2, format!("{name} ← {} {}", src + 1, blocks[src].name));
                }
            }
        });
        let Some((src, dest, port)) = wire else { return false };
        match connect(blocks, src, dest, port) {
            Ok(changed) => {
                *selected = dest;
                self.armed = None;
                self.rejection = None;
                changed
            }
            Err(e) => {
                self.rejection = Some(e);
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> Draft {
        Draft::read(include_bytes!("../../../examples/graphs/SeaGlass.json")).unwrap()
    }

    #[test]
    fn rejected_wires_do_not_replace_existing_inputs() {
        let mut nodes = example().blocks().unwrap();
        let original = nodes.clone();
        for (src, dst, port) in [(1, 1, 0), (11, 1, 0), (128, 1, 0), (0, 128, 0), (0, 0, 0), (0, 1, 1), (0, 11, 3)] {
            assert!(connect(&mut nodes, src, dst, port).is_err());
            assert_eq!(nodes, original);
        }
        assert!(!connect(&mut nodes, 0, 1, 0).unwrap());
        nodes[1].op = Op::Outputs;
        assert!(connect(&mut nodes, 1, 4, 2).is_err());
    }

    #[test]
    fn shared_branch_round_trips_through_the_checked_pair() {
        let draft = example();
        let mut nodes = draft.blocks().unwrap();
        assert_eq!(nodes.len(), 12);
        nodes[4].name = "envelope".into();
        assert!(connect(&mut nodes, 4, 11, 2).unwrap());
        let edited = draft.with_blocks(&nodes).unwrap();
        let (bytes, recipe) = edited.prepare().unwrap();
        let package = recipe.pack().unwrap();
        assert!(craft_ext::pair::check(&bytes, &package, "EffectCraft").is_ok());
        assert!(craft_ext::pair::check(&draft.source().unwrap(), &package, "EffectCraft").is_err());
        assert_eq!(Draft::read(&bytes).unwrap().blocks().unwrap(), nodes);
        assert_eq!(nodes[6].inputs[1], 4);
        assert_eq!(nodes[7].inputs[0], 4);
    }

    #[test]
    fn prediction_tracks_the_full_plan_and_invalidates_armed_indices() {
        let draft = example();
        let mut panel = Panel { armed: Some(11), ..Default::default() };
        panel.predict(Some(&draft));
        assert!(panel.armed.is_none());
        assert_eq!(panel.cost.unwrap(), draft.recipe().unwrap().field.unwrap().plan_cost().unwrap());
        let mut nodes = draft.blocks().unwrap();
        nodes[1].name = "rgb".into();
        let invalid = draft.with_blocks(&nodes);
        assert!(invalid.is_err());
        panel.predict(invalid.as_ref().ok());
        assert!(panel.cost.is_none());
    }

    #[test]
    fn terminal_ports_follow_the_adapter_without_changing_arity() {
        assert_eq!(port_names(Op::Outputs, Reference::Dialogue), &["votes", "mics", "fade"]);
        assert_eq!(port_names(Op::Outputs, Reference::Pulse), &["weights", "color", "tone"]);
        assert_eq!(port_names(Op::Outputs, Reference::Formation), Op::Outputs.ports());
    }
}
