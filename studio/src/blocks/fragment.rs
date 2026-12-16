use craft_plugin_review::{Block, Draft, Fragment};
use eframe::egui::{self, Ui};
use rfd::FileDialog;

pub(super) struct Panel {
    at: usize,
    output: String,
    ancestors: u128,
    ports: u128,
    name: String,
    chosen: Option<Connections>,
    notice: Option<Result<String, String>>,
}

struct Connections {
    item: Fragment,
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
        Ok(Self { at, name: output.clone(), output, ancestors, ports: Fragment::suggested_inputs(blocks, at)?, chosen: None, notice: None })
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
            Ok(Connections { item, program, wires, feed, passes: 1 })
        }) {
            Ok(chosen) => self.chosen = Some(chosen),
            Err(e) => self.notice = Some(Err(e)),
        }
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
        if let Some(conn) = &mut self.chosen {
            ui.strong(conn.item.name());
            if ui.add(egui::Slider::new(&mut conn.passes, 1..=Fragment::MAX_PASSES).text("Passes")).changed() {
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
            ui.label(format!("Adds {cost} blocks in {} passes", conn.passes));
            ui.collapsing("Calculation", |ui| {
                ui.monospace(&conn.program);
            });
            for (i, (port, wire)) in conn.item.inputs().iter().zip(&mut conn.wires).enumerate() {
                ui.horizontal(|ui| {
                    ui.label(port);
                    let label = wire.and_then(|v| blocks.get(v)).map_or("Choose a block", |b| b.name.as_str());
                    egui::ComboBox::from_id_salt(("fragment", i)).selected_text(label).show_ui(ui, |ui| {
                        for (j, b) in blocks[..=self.at].iter().enumerate() {
                            if ui.selectable_value(wire, Some(j), format!("{} · {}", b.name, b.op.name())).changed() {
                                self.notice = None;
                            }
                        }
                    });
                });
            }
            let total = blocks.len() + cost;
            let issue = if total > Block::LIMIT {
                Some(format!("Free {} blocks to insert this fragment.", total - Block::LIMIT))
            } else if !conn.wires.contains(&Some(self.at)) {
                Some(format!("Connect one input to {}.", self.output))
            } else if conn.wires.iter().any(Option::is_none) {
                Some("Connect every input.".to_owned())
            } else {
                None
            };
            if let Some(issue) = issue {
                ui.weak(issue);
            } else if ui.button(format!("Insert and preview · {total} of {} blocks", Block::LIMIT)).clicked() {
                let pairs: Vec<_> = conn
                    .item
                    .inputs()
                    .iter()
                    .zip(&conn.wires)
                    .filter_map(|(port, wire)| wire.and_then(|i| blocks.get(i)).map(|b| (port.as_str(), b.name.as_str())))
                    .collect();
                match draft().and_then(|d| conn.item.iterate(&d, &self.output, &pairs, feed, conn.passes)).and_then(|next| next.blocks()) {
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
