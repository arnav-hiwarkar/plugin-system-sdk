use super::*;

fn node(name: &str, op: Op) -> Node {
    Node { name: name.into(), op }
}

fn edge(from: &str, port: Port, to: &str) -> Edge {
    Edge { from: from.into(), to: to.into(), port }
}

fn curves() -> Graph {
    let mut lifted = Curves::default();
    lifted.master[0][1] = 12;
    Graph {
        schema: SCHEMA_ID.into(),
        id: "studio.example.print".into(),
        version: [1, 0, 0],
        title: "Print".into(),
        nodes: vec![node("base", Op::Selection), node("print", Op::Curves(Curves::default())), node("lift", Op::Curves(lifted))],
        edges: vec![edge("lift", Port::Layers, "print"), edge("base", Port::Layers, "lift")],
        output: "print".into(),
    }
}

#[test]
fn edge_order_survives_all_three_photo_routes() {
    let mut g = curves();
    let Command::CurveStack(adjustments) = g.compile().unwrap().command else { panic!() };
    assert_eq!(Op::Curves(adjustments[0].clone()), g.nodes[2].op);
    assert_eq!(Op::Curves(adjustments[1].clone()), g.nodes[1].op);
    g.nodes[0].op = Op::Channels { blend: Combine::Subtract, invert: true };
    assert_eq!(g.compile().unwrap().command, Command::Develop(Develop { blend: Combine::Subtract, invert: true, adjustments: adjustments.clone() }));

    let matte = Matte { limit_to_selection: true, ..Default::default() };
    g.nodes[0].op = Op::Mask(matte.clone());
    g.edges[1].port = Port::Mask;
    let mut plan = Finish { matte, retouch: None, adjustments };
    assert_eq!(g.compile().unwrap().command, Command::Finish(plan.clone()));
    g.nodes.push(node("repair", Op::Repair(Retouch::default())));
    g.edges[1].to = "repair".into();
    g.edges.push(edge("repair", Port::Layers, "lift"));
    plan.retouch = Some(Retouch::default());
    let tool = Graph::read(&serde_json::to_vec(&g).unwrap()).unwrap().compile().unwrap();
    assert_eq!(tool.command, Command::Finish(plan));
    assert_eq!(Tool::read(&serde_json::to_vec(&tool).unwrap()).unwrap(), tool);
}

#[test]
fn invalid_connections_never_drop_a_node_or_choose_a_winner() {
    let reject = |change: fn(&mut Graph), message: &str| {
        let mut g = curves();
        change(&mut g);
        let reason = g.compile().unwrap_err();
        assert!(reason.contains(message), "{reason}");
    };
    reject(|g| g.output = "gone".into(), "Unknown");
    reject(|g| g.edges[0].from = "gone".into(), "Unknown");
    reject(|g| g.nodes[0].name = "lift".into(), "Duplicate");
    reject(|g| g.edges[1].to = "print".into(), "Conflicting");
    reject(|g| g.edges[0].from = "base".into(), "branch");
    reject(|g| g.edges[0].port = Port::Cuts, "Incompatible");
    reject(|g| g.nodes[1].op = Op::Repair(Retouch::default()), "Incompatible");
    reject(|g| g.output = "lift".into(), "unused");
    reject(|g| g.edges[1].from = "print".into(), "Cycle");
    reject(|g| g.nodes.resize(7, node("extra", Op::Selection)), "nodes");
    reject(|g| g.edges.resize(6, edge("x", Port::Cuts, "y")), "edges");
}

#[test]
fn cannot_override_scope_or_bypass_native_limits() {
    let mut g = curves();
    let mut json = serde_json::to_value(&g).unwrap();
    json["permission"] = "custom".into();
    assert!(Graph::read(&serde_json::to_vec(&json).unwrap()).is_err());
    assert!(Graph::read(&vec![b' '; MAX_BYTES + 1]).is_err());

    g.nodes[0].op = Op::Mask(Matte::default());
    g.edges[1].port = Port::Mask;
    assert!(g.compile().is_err()); // unscoped mask
    g.nodes[0].op = Op::Mask(Matte { limit_to_selection: true, ..Default::default() });
    for name in ["third", "fourth", "fifth"] {
        g.nodes.push(node(name, Op::Curves(Curves::default())));
        g.edges.push(edge(&g.output, Port::Layers, name));
        g.output = name.into();
    }
    assert_eq!(g.nodes.len(), MAX_NODES);
    assert!(g.compile().is_err()); // fifth adjustment
}

#[test]
fn removing_a_curve_keeps_selection_scope_and_checks_the_reader() {
    use crate::{Review, library::Host};
    let mut graph = curves();
    let mut review = Review::default();
    let previous = BTreeMap::from([("tool.curve_stack".to_string(), 1)]);
    review.import(&graph.compile().unwrap().pack().unwrap()).unwrap();
    assert!(review.descriptor().unwrap().compatibility(Host::PhotoCraft, &previous).is_ok());

    graph.nodes.pop();
    graph.edges = vec![edge("base", Port::Layers, "print")];
    let tool = graph.compile().unwrap();
    assert!(matches!(&tool.command, Command::CurveStack(rows) if rows.len() == 1));
    review.import(&tool.pack().unwrap()).unwrap();
    let descriptor = review.descriptor().unwrap();
    assert!(descriptor.compatibility(Host::PhotoCraft, &BTreeMap::new()).is_ok());
    assert!(descriptor.compatibility(Host::PhotoCraft, &previous).unwrap_err().contains("tool.curve_stack"));
    assert!(descriptor.compatibility(Host::FilmCraft, &BTreeMap::new()).is_err());
}

#[test]
fn a_tile_stays_private_to_its_cycle_and_keeps_native_motion_limits() {
    use crate::{
        Review,
        library::{Host, Route},
    };
    let pattern: Pattern = serde_json::from_slice(include_bytes!("../../../../examples/pattern.json")).unwrap();
    let mut graph = curves();
    graph.output = "cycle".into();
    graph.nodes = vec![node("cycle", Op::Cycle { period: [256, 128], frames: 180, travel: [-1, 2] }), node("tile", Op::Tile(pattern.clone()))];
    graph.edges = vec![edge("tile", Port::Texture, "cycle")];
    let tool = Graph::read(&serde_json::to_vec(&graph).unwrap()).unwrap().compile().unwrap();
    let motion = Motion { pattern, period: [256, 128], frames: 180, travel: [-1, 2] };
    assert_eq!(tool.command, Command::TileMotion(motion));
    let mut review = Review::default();
    review.import(&tool.pack().unwrap()).unwrap();
    let info = review.descriptor().unwrap();
    assert!(!info.status.enabled);
    assert!(info.targets.iter().any(|t| t.host == Host::FilmCraft && t.route == Route::Generator));
    assert!(review.tool_offer(Host::EffectCraft).is_ok());
    assert!(review.tool_offer(Host::PhotoCraft).is_err());
    let reduced = BTreeMap::from([("tool.tile_motion".to_string(), 0)]);
    assert!(info.compatibility(Host::FilmCraft, &reduced).is_err());

    graph.edges[0].port = Port::Layers;
    assert!(graph.compile().is_err());
    graph.edges[0].port = Port::Texture;
    graph.nodes[0].op = Op::Cycle { period: [7, 128], frames: 180, travel: [0, 1] };
    assert!(graph.compile().is_err());
    graph.nodes.remove(0);
    graph.edges.clear();
    graph.output = "tile".into();
    assert!(graph.compile().is_err());
}

#[test]
fn export_preserves_every_native_command_including_retouch_without_curves() {
    let mut g = curves();
    let mut tool = g.compile().unwrap();
    let check = |tool: &Tool| {
        let graph = Graph::from_tool(tool).unwrap();
        let saved = graph.editable_bytes().unwrap();
        assert!(saved.len() <= MAX_BYTES);
        let decoded = Graph::read(&saved).unwrap();
        assert_eq!(decoded, graph);
        assert_eq!(decoded.compile().unwrap().pack().unwrap(), tool.pack().unwrap());
    };
    check(&tool);
    let labelled = Graph::read(&g.editable_bytes().unwrap()).unwrap();
    assert_eq!(labelled, g);
    assert_eq!(labelled.path().unwrap()[1].name, "lift");
    g.nodes[0].op = Op::Channels { blend: Combine::Exclude, invert: true };
    check(&g.compile().unwrap());
    let matte = Matte { limit_to_selection: true, ..Default::default() };
    tool.command = Command::Finish(Finish { matte, retouch: Some(Retouch::default()), adjustments: vec![] });
    check(&tool);
    let Command::Finish(f) = &mut tool.command else { unreachable!() };
    f.adjustments.resize(4, Curves::default());
    check(&tool);
    tool.command = Command::CutNotes { quiet: Quiet::default(), prefix: "Join".into() };
    check(&tool);
    let pattern = serde_json::from_slice(include_bytes!("../../../../examples/pattern.json")).unwrap();
    tool.command = Command::TileMotion(Motion { pattern, period: [256, 128], frames: 180, travel: [-1, 2] });
    check(&tool);
    tool.command = Command::Curves(Curves::default());
    assert!(!Graph::supports(&tool.command));
    assert!(Graph::from_tool(&tool).is_err());
}

#[test]
fn authored_graph_export_refuses_invalid_connections_before_serializing() {
    let mut g = curves();
    g.edges[0].port = Port::Texture;
    assert!(g.editable_bytes().is_err());
}
