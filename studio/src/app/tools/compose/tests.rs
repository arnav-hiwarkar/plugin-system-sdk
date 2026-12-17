use super::super::{Change, Command, Designer};
use super::*;
use craft_plugin_review::{
    compose::{Edge, Node, Port, SCHEMA_ID},
    develop::Combine,
    field::{adjust::Curves, matte::Matte},
    library::Host,
};
use std::fs;

fn selection() -> Graph {
    Graph {
        schema: SCHEMA_ID.into(),
        id: "org.example.selected".into(),
        title: "Selection".into(),
        version: [2, 0, 1],
        nodes: vec![Node { name: "lift".into(), op: Op::Curves(Curves::default()) }, Node { name: "base".into(), op: Op::Selection }],
        edges: vec![Edge { from: "base".into(), to: "lift".into(), port: Port::Layers }],
        output: "lift".into(),
    }
}

fn read(graph: &Graph) -> Result<Import, String> {
    Import::read(&serde_json::to_vec(graph).unwrap())
}

#[test]
fn review_follows_connections_and_discloses_native_outputs() {
    let mut graph = selection();
    let proposal = read(&graph).unwrap();
    assert_eq!(proposal.steps.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["base", "lift"]);
    assert!(!proposal.output.status.enabled);
    assert!(matches!(proposal.tool.command, Command::CurveStack(ref layers) if layers.len() == 1));
    assert!(proposal.output.targets.iter().any(|target| target.host == Host::PhotoCraft && target.refusal.is_none()));
    assert!(!proposal.output.targets.iter().any(|target| target.host == Host::FilmCraft && target.refusal.is_none()));

    graph.nodes[1].op = Op::Channels { blend: Combine::Subtract, invert: true };
    let proposal = read(&graph).unwrap();
    assert!(proposal.steps[0].1.contains("new alpha channel"));
    assert!(matches!(proposal.tool.command, Command::Develop(d) if d.invert && d.blend == Combine::Subtract));

    graph.nodes[1].op = Op::Mask(Matte { limit_to_selection: true, ..Default::default() });
    graph.edges[0].port = Port::Mask;
    assert!(matches!(read(&graph).unwrap().tool.command, Command::Finish(_)));

    graph.nodes[1].op = Op::Quiet(Default::default());
    graph.nodes[0].op = Op::Notes { prefix: "Check cut".into() };
    graph.edges[0].port = Port::Cuts;
    let proposal = read(&graph).unwrap();
    assert!(proposal.steps[1].1.contains("Check cut"));
    assert!(matches!(proposal.tool.command, Command::CutNotes { .. }));
    assert!(proposal.output.targets.iter().any(|target| target.host == Host::FilmCraft && target.refusal.is_none()));
}

#[test]
fn refuse_oversized_input_invalid_wiring_and_invalid_settings() {
    assert!(Import::read(&vec![b' '; MAX_BYTES + 1]).is_err());
    let mut graph = selection();
    graph.edges[0].port = Port::Cuts;
    assert!(read(&graph).is_err());
    graph.edges[0].port = Port::Mask;
    graph.nodes[1].op = Op::Mask(Matte::default());
    assert!(read(&graph).is_err());
}

#[test]
fn either_cancellation_keeps_invalid_unsaved_json_and_previous_controls() {
    let mut designer = Designer::new();
    let prior = designer.tool.clone();
    designer.edit_json().unwrap();
    designer.source.as_mut().unwrap().text = "{".into();
    for convert in [false, true] {
        designer.request(Change::ReviewGraph(Box::new(read(&selection()).unwrap())));
        assert!(matches!(designer.pending, Some(Change::ReviewGraph(_))));
        if convert {
            designer.answer(true);
            assert!(matches!(designer.pending, Some(Change::Convert(_))));
        }
        designer.answer(false);
        assert!(designer.pending.is_none());
        assert_eq!(designer.tool, prior);
        assert_eq!(designer.source.as_ref().unwrap().text, "{");
        assert!(designer.dirty());
    }
    designer.request(Change::ReviewGraph(Box::new(read(&selection()).unwrap())));
    designer.answer(true);
    designer.answer(true);
    assert!(designer.source.is_none());
    assert_eq!(designer.tool, selection().compile().unwrap());
    assert!(designer.dirty());
}

#[test]
fn save_publishes_only_the_approved_snapshot_and_keeps_the_graph_separate() {
    let folder = std::env::temp_dir().join(format!(
        "studio-compose-{}-{}",
        std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
    ));
    fs::create_dir(&folder).unwrap();
    let input = folder.join("graph.json");
    fs::write(&input, vec![b' '; MAX_BYTES + 1]).unwrap();
    assert!(Import::open(&input).is_err());
    fs::write(&input, serde_json::to_vec(&selection()).unwrap()).unwrap();
    let proposal = Import::open(&input).unwrap();
    let expected = proposal.tool.clone();
    let digest = proposal.output.status.digest.clone();
    let mut designer = Designer::new();
    designer.request(Change::ReviewGraph(Box::new(proposal)));
    fs::write(&input, b"changed after open").unwrap();
    designer.answer(true);
    assert!(designer.dirty());
    assert_eq!(designer.tool, expected);
    assert!(designer.save(&folder).unwrap().contains(&digest));
    assert!(!designer.dirty());
    let json = folder.join(format!("{}.json", expected.id));
    let package = folder.join(format!("{}.craftplugin", expected.id));
    designer.tool.title.push_str(" revised");
    assert!(designer.save(&folder).is_err());
    assert!(designer.dirty());
    assert_eq!(fs::read(&input).unwrap(), b"changed after open");
    assert_eq!(Tool::read(&fs::read(&json).unwrap()).unwrap(), expected);
    assert_eq!(fs::read(&package).unwrap(), expected.pack().unwrap());
    for path in [input, json, package] {
        fs::remove_file(path).unwrap();
    }
    fs::remove_dir(folder).unwrap();
}

#[test]
fn loop_conversion_discloses_both_destinations_and_preserves_the_package() {
    let native = super::super::starter("tile-motion", "org.example.loop").unwrap();
    let Command::TileMotion(motion) = native.command.clone() else { unreachable!() };
    let mut graph = selection();
    graph.id = native.id.clone();
    graph.title = native.title.clone();
    graph.version = native.version;
    graph.nodes[1].op = Op::Tile(motion.pattern);
    graph.nodes[0].op = Op::Cycle { frames: motion.frames, travel: motion.travel, period: motion.period };
    graph.edges[0].port = Port::Texture;
    let proposal = read(&graph).unwrap();
    assert!(proposal.steps[0].1.contains("RGBA"));
    assert!(proposal.steps[1].1.contains("solid") && proposal.steps[1].1.contains("bin"));
    assert_eq!(proposal.tool.pack().unwrap(), native.pack().unwrap());
}

#[test]
fn exporting_an_edited_graph_copy_leaves_the_tool_unsaved_and_reimports_exactly() {
    let mut editor = Designer::new();
    editor.request(Change::ReviewGraph(Box::new(read(&selection()).unwrap())));
    assert!(!editor.answer(true));
    assert!(editor.dirty());
    editor.tool.id = "org.example.edited".into();
    let Command::CurveStack(rows) = &mut editor.tool.command else { panic!() };
    rows[0].master[0][1] = 12;
    let folder = std::env::temp_dir().join(format!(
        "studio-graph-copy-{}-{}",
        std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
    ));
    fs::create_dir(&folder).unwrap();
    let path = folder.join("edited.graph.json");
    craft_ext::tool::compose::save_graph(&editor.tool, &path).unwrap();
    let restored = Import::open(&path).unwrap();
    assert_eq!(restored.tool.pack().unwrap(), editor.tool.pack().unwrap());
    assert!(editor.dirty());
    assert!(editor.pending.is_none());
    fs::remove_dir_all(folder).unwrap();
}
