use craft_brush_pack::{EXAMPLE_PACK, KNOWN_CAPABILITIES, Mask, Pack, Refusal, StrokePoint};

fn pack() -> Pack {
    Pack::load(EXAMPLE_PACK, &KNOWN_CAPABILITIES).expect("example pack loads")
}

fn line(pressure: f32) -> Vec<StrokePoint> {
    vec![StrokePoint { x: 4.0, y: 16.0, pressure }, StrokePoint { x: 28.0, y: 16.0, pressure }]
}

#[test]
fn example_pack_has_two_distinct_presets() {
    let pack = pack();
    assert!(pack.brushes().len() >= 2);
    assert_ne!(pack.brush("soft-airbrush").unwrap(), pack.brush("hard-liner").unwrap());
}

#[test]
fn host_without_pressure_refuses_exactly_that_capability() {
    assert_eq!(Pack::load(EXAMPLE_PACK, &["mask.paint"]), Err(Refusal::UnsupportedCapability("input.pressure".into())));
}

#[test]
fn unknown_capability_is_named() {
    let json = EXAMPLE_PACK.replace("\"input.pressure\"]", "\"input.pressure\", \"run.code\"]");
    assert_eq!(Pack::load(&json, &KNOWN_CAPABILITIES), Err(Refusal::UnknownCapability("run.code".into())));
}

#[test]
fn pressure_use_must_be_declared() {
    let json = EXAMPLE_PACK.replace("[\"mask.paint\", \"input.pressure\"]", "[\"mask.paint\"]");
    assert_eq!(Pack::load(&json, &["mask.paint"]), Err(Refusal::UndeclaredPressure("soft-airbrush".into())));
}

#[test]
fn hostile_packs_are_refused() {
    let cases = [
        EXAMPLE_PACK.replace("\"format\": 1", "\"format\": 2"),
        EXAMPLE_PACK.replace("\"radius\": 6.0", "\"radius\": 1000.0"),
        EXAMPLE_PACK.replace("\"spacing\": 0.25", "\"spacing\": 0.0"),
        EXAMPLE_PACK.replace("\"hard-liner\"", "\"soft-airbrush\""),
        EXAMPLE_PACK.replace("\"flow\": 0.35,", "\"flow\": 0.35, \"path\": \"/etc/passwd\","),
        "x".repeat(20_000),
        String::new(),
    ];
    for json in cases {
        assert!(Pack::load(&json, &KNOWN_CAPABILITIES).is_err(), "accepted {json:.60}");
    }
}

#[test]
fn dabs_are_ordered_and_deterministic() {
    let brush = pack().brush("hard-liner").unwrap().clone();
    let a = brush.dabs(&line(1.0)).unwrap();
    assert_eq!(a, brush.dabs(&line(1.0)).unwrap());
    assert!(a.windows(2).all(|w| w[1].x > w[0].x));
}

#[test]
fn more_pressure_paints_more() {
    let brush = pack().brush("soft-airbrush").unwrap().clone();
    let total = |p| {
        let mut mask = Mask::new(32, 32).unwrap();
        brush.paint(&mut mask, &line(p)).unwrap();
        mask.data().iter().map(|&v| u32::from(v)).sum::<u32>()
    };
    assert!(total(1.0) > total(0.3));
    assert!(total(0.3) > 0);
}

#[test]
fn hostile_strokes_and_masks_are_refused() {
    let brush = pack().brush("hard-liner").unwrap().clone();
    assert!(brush.dabs(&[]).is_err());
    assert!(brush.dabs(&[StrokePoint { x: f32::NAN, y: 0.0, pressure: 1.0 }]).is_err());
    assert!(brush.dabs(&[StrokePoint { x: 0.0, y: 0.0, pressure: 2.0 }]).is_err());
    let zigzag: Vec<StrokePoint> = (0..256).map(|i| StrokePoint { x: if i % 2 == 0 { -1000.0 } else { 1000.0 }, y: 0.0, pressure: 0.0 }).collect();
    assert_eq!(brush.dabs(&zigzag), Err(Refusal::TooManyDabs));
    assert!(Mask::new(0, 4).is_err());
    assert!(Mask::new(8193, 4).is_err());
    assert!(Mask::new(8192, 8192).is_err());
    assert!(Mask::new(4096, 4).is_ok());
}

#[test]
fn demo_runs_the_example() {
    let text = craft_brush_pack::demo();
    assert!(text.contains("hard-liner") && text.contains("UnsupportedCapability"));
}
