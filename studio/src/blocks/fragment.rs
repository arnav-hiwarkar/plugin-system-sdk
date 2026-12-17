use craft_plugin_review::{Block, Draft, Fragment, Subgraph};
use eframe::egui::{self, Ui};
use rfd::FileDialog;

pub(super) struct Panel {
    at: usize,
    output: String,
    ancestors: u128,
    ports: u128,
    name: String,
    chosen: Option<Connections>,
    source: String,
    notice: Option<Result<String, String>>,
}

struct Connections {
    item: Fragment,
    pinned: Option<Subgraph>,
    program: String,
    wires: Vec<Option<usize>>,
    passes: usize,
    feed: usize,
}

pub(super) enum Choice {
    Stay,
    Back,
    Insert(Vec<Block>, usize),
}

impl Panel {
    pub(super) fn open(blocks: &[Block], at: usize) -> Result<Self, String> {
        let ancestors = Block::dependencies(blocks, at)? & !(1u128 << at);
        let output = blocks[at].name.clone();
        Ok(Self {
            at,
            name: output.clone(),
            output,
            ancestors,
            ports: Fragment::suggested_inputs(blocks, at)?,
            chosen: None,
            source: String::new(),
            notice: None,
        })
    }

    fn choose(&mut self, item: Result<Fragment, String>, blocks: &[Block]) {
        self.notice = None;
        self.chosen = None;
        match item.and_then(|item| {
            let program = item.program()?.join("\n");
            let mut wires: Vec<_> = item.inputs().iter().map(|input| blocks[..=self.at].iter().position(|b| b.name == *input)).collect();
            if !wires.contains(&Some(self.at))
                && let Some(last) = wires.iter_mut().rev().find(|w| w.is_none())
            {
                *last = Some(self.at);
            }
            let feed = wires.iter().position(|v| *v == Some(self.at)).unwrap_or(0);
            Ok(Connections { item, program, wires, feed, passes: 1, pinned: None })
        }) {
            Ok(chosen) => self.chosen = Some(chosen),
            Err(e) => self.notice = Some(Err(e)),
        }
    }

    fn subgraphs(&mut self, ui: &mut Ui, blocks: &[Block]) {
        ui.collapsing("Pinned subgraphs", |ui| {
            ui.label("Paste a self-contained definition or edit the example. A new pin accepts all changes, including nested calls.");
            let example = ui.button("Load Dusk example").clicked();
            if example {
                self.source = String::from_utf8_lossy(Subgraph::EXAMPLE).into_owned();
            }
            let label = ui.label("Subgraph JSON");
            if egui::ScrollArea::vertical()
                .max_height(180.0)
                .show(ui, |ui| {
                    ui.add(egui::TextEdit::multiline(&mut self.source).code_editor().char_limit(Subgraph::MAX_BYTES)).labelled_by(label.id).changed()
                })
                .inner
            {
                self.chosen = None;
                self.notice = None;
            }
            let verify = ui.button("Verify pin and connect").clicked();
            let repin = ui.button("Accept changes and create new pin").clicked();
            if example || verify || repin {
                let result = if repin { Subgraph::repin(self.source.as_bytes()) } else { Subgraph::read(self.source.as_bytes()) };
                match result.and_then(|graph| {
                    if repin {
                        self.source = String::from_utf8(graph.source()?).map_err(|e| e.to_string())?;
                    }
                    Ok(graph)
                }) {
                    Ok(graph) => {
                        self.choose(Ok(graph.expanded().clone()), blocks);
                        if let Some(conn) = &mut self.chosen {
                            if let Some(at) = conn.item.inputs().iter().position(|p| graph.input_kind(p) == Some("field"))
                                && conn.wires[at].is_none()
                                && let Some(old) = conn.wires.iter().position(|w| *w == Some(self.at))
                                && conn.item.inputs()[old] != self.output
                            {
                                conn.wires.swap(old, at);
                            }
                            conn.pinned = Some(graph);
                        }
                    }
                    Err(e) => self.choose(Err(e), blocks),
                }
            }
            if ui.button("Copy subgraph JSON").clicked() {
                ui.ctx().copy_text(self.source.clone());
            }
        });
    }

    fn save(&self, draft: &Draft, blocks: &[Block]) -> Result<Option<String>, String> {
        let names: Vec<_> =
            blocks[..self.at].iter().enumerate().filter(|(i, _)| self.ports & (1u128 << *i) != 0).map(|(_, b)| b.name.as_str()).collect();
        let item = Fragment::extract(draft, &self.name, &self.output, &names)?;
        let bytes = item.source()?;
        let Some(path) =
            FileDialog::new().add_filter("Recipe fragment", &["json"]).set_file_name(format!("{}.fragment.json", self.output)).save_file()
        else {
            return Ok(None);
        };
        if !path.extension().and_then(|s| s.to_str()).is_some_and(|s| s.eq_ignore_ascii_case("json")) {
            return Err("Choose a .json file.".into());
        }
        craft_ext::publish(&path, &bytes, false).map_err(|e| e.to_string())?;
        Ok(Some(format!("Saved {} · {} blocks", path.display(), item.cost())))
    }

    fn export(&mut self, ui: &mut Ui, blocks: &[Block], draft: &impl Fn() -> Result<Draft, String>) {
        ui.weak("Choose where the calculation starts. Each checked block becomes a named input. Its upstream work stays in this draft.");
        ui.horizontal(|ui| {
            ui.label("Name");
            ui.add(egui::TextEdit::singleline(&mut self.name).char_limit(32).desired_width(160.0));
        });
        for (i, b) in blocks[..self.at].iter().enumerate() {
            if self.ancestors & (1 << i) == 0 {
                continue;
            }
            let mut checked = self.ports & (1 << i) != 0;
            if ui.checkbox(&mut checked, format!("{} · {}", b.name, b.op.name())).changed() {
                self.ports ^= 1 << i;
                self.notice = None;
            }
        }
        let n = self.ports.count_ones() as usize;
        if ui.add_enabled((1..=Fragment::MAX_INPUTS).contains(&n), egui::Button::new(format!("Save fragment… · {n} inputs"))).clicked() {
            self.notice = draft().and_then(|d| self.save(&d, blocks)).transpose();
        }
    }

    pub(super) fn show(&mut self, ui: &mut Ui, blocks: &[Block], draft: impl Fn() -> Result<Draft, String>) -> Choice {
        ui.heading(format!("Fragments · {}", self.output));
        if ui.button("Back to blocks").clicked() {
            return Choice::Back;
        }
        ui.weak("Insert after the selected block. Its later connections will use the new result. Review and edit the expanded blocks before keeping the program.");
        ui.horizontal_wrapped(|ui| {
            ui.menu_button("Examples…", |ui| {
                for &(name, bytes) in Fragment::EXAMPLES {
                    if ui.button(name).clicked() {
                        self.choose(Fragment::read(bytes), blocks);
                        ui.close();
                    }
                }
            });
            if ui.button("Open fragment…").clicked()
                && let Some(file) = FileDialog::new().add_filter("Recipe fragment", &["json"]).pick_file()
            {
                self.choose(craft_ext::bounded(&file, Fragment::MAX_BYTES).map_err(|e| e.to_string()).and_then(|data| Fragment::read(&data)), blocks);
            }
        });
        self.subgraphs(ui, blocks);
        if let Some(conn) = &mut self.chosen {
            ui.strong(conn.item.name());
            if let Some(graph) = &conn.pinned {
                ui.label(format!("SHA-256 {}", graph.pin()));
            } else if ui.add(egui::Slider::new(&mut conn.passes, 1..=Fragment::MAX_PASSES).text("Passes")).changed() {
                self.notice = None;
            }
            if conn.passes > 1 {
                ui.label("Choose which input receives the previous result. All other inputs and controls stay fixed.");
                for (i, port) in conn.item.inputs().iter().enumerate() {
                    if ui.radio_value(&mut conn.feed, i, format!("Repeat into {port}")).changed() {
                        self.notice = None;
                    }
                }
            }
            let feed = &conn.item.inputs()[conn.feed];
            let cost = match conn.item.iteration_cost(feed, conn.passes) {
                Ok(n) => n,
                Err(e) => {
                    ui.label(e);
                    return Choice::Stay;
                }
            };
            if conn.pinned.is_some() {
                ui.label(format!("Adds {cost} blocks after expansion"));
            } else {
                ui.label(format!("Adds {cost} blocks in {} passes", conn.passes));
            }
            ui.collapsing("Calculation", |ui| {
                ui.monospace(&conn.program);
            });
            for (i, (port, wire)) in conn.item.inputs().iter().zip(&mut conn.wires).enumerate() {
                ui.horizontal(|ui| {
                    let kind = conn.pinned.as_ref().and_then(|g| g.input_kind(port)).unwrap_or("field");
                    let port_label = ui.label(format!("{port} · {kind}"));
                    let label = wire.and_then(|v| blocks.get(v)).map_or("Choose a block", |b| b.name.as_str());
                    egui::ComboBox::from_id_salt(("fragment", i))
                        .selected_text(label)
                        .show_ui(ui, |ui| {
                            for (j, b) in blocks[..=self.at].iter().enumerate() {
                                if ui.selectable_value(wire, Some(j), format!("{} · {}", b.name, b.op.name())).changed() {
                                    self.notice = None;
                                }
                            }
                        })
                        .response
                        .labelled_by(port_label.id);
                });
            }
            let total = blocks.len() + cost;
            let pairs: Vec<_> = conn
                .item
                .inputs()
                .iter()
                .zip(&conn.wires)
                .filter_map(|(port, wire)| wire.and_then(|i| blocks.get(i)).map(|b| (port.as_str(), b.name.as_str())))
                .collect();
            let issue = if total > Block::LIMIT {
                Some(format!("Free {} blocks to insert this fragment.", total - Block::LIMIT))
            } else if !conn.wires.contains(&Some(self.at)) {
                Some(format!("Connect one input to {}.", self.output))
            } else if conn.wires.iter().any(Option::is_none) {
                Some("Connect every input.".to_owned())
            } else {
                conn.pinned.as_ref().and_then(|graph| graph.check_inputs(&blocks[..=self.at], &pairs).err())
            };
            if let Some(issue) = issue {
                ui.weak(issue);
            } else if ui.button(format!("Insert and preview · {total} of {} blocks", Block::LIMIT)).clicked() {
                match draft()
                    .and_then(|d| match &conn.pinned {
                        Some(graph) => graph.insert(graph.pin(), &d, &self.output, &pairs),
                        None => conn.item.iterate(&d, &self.output, &pairs, feed, conn.passes),
                    })
                    .and_then(|next| next.blocks())
                {
                    Ok(next) => return Choice::Insert(next, self.at + cost),
                    Err(e) => self.notice = Some(Err(e)),
                }
            }
        }
        if self.ancestors != 0 {
            ui.separator();
            ui.collapsing("Save this branch as a fragment", |ui| self.export(ui, blocks, &draft));
        }
        match &self.notice {
            Some(Ok(text)) => {
                ui.label(text.as_str());
            }
            Some(Err(e)) => {
                ui.colored_label(ui.visuals().error_fg_color, e.as_str());
            }
            None => {}
        }
        Choice::Stay
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dusk_connects_to_the_existing_seaglass_weight_without_changing_the_preview_source() {
        let draft = Draft::read(include_bytes!("../../../examples/graphs/SeaGlass.json")).unwrap();
        let before = draft.blocks().unwrap();
        let at = before.iter().position(|b| b.name == "result").unwrap();
        let panel = Panel::open(&before, at).unwrap();
        let graph = Subgraph::read(Subgraph::EXAMPLE).unwrap();
        let pairs = [("image", panel.output.as_str()), ("amount", "weight")];
        graph.check_inputs(&before[..=at], &pairs).unwrap();
        let next = graph.insert(graph.pin(), &draft, &panel.output, &pairs).unwrap();
        let expanded = next.blocks().unwrap();
        assert_eq!(&expanded[..=at], &before[..=at]);
        assert_eq!(expanded.len(), before.len() + graph.expanded().cost());
        assert_eq!(draft.blocks().unwrap(), before);
    }
}
