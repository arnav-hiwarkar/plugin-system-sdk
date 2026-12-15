use craft_ext_core::glow::{Declaration, GlowValidationError::*, Operand::*, Operation, Strength, validate_recipe};
use craft_ext_core::id::ExtensionId;

const FINISHES: &[&str] = &["exact", "EC255", "PC255"];

fn reference() -> Declaration<'static> {
    Declaration {
        id: "org.example.glow",
        shape: "Glow1",
        entry: "glow",
        inputs: 1,
        outputs: 1,
        strength: Strength { key: "strength", kind: "f32", min: 0., max: 1., default: 1. },
        finishes: FINISHES,
        operations: &[
            Operation { name: "bright", version: 1, declared_len: 2, operands: &[Source, Float(0.8)] },
            Operation { name: "blur", version: 1, declared_len: 2, operands: &[Bright, Pixels(24.)] },
            Operation { name: "light", version: 1, declared_len: 4, operands: &[Source, Spread, Slot("strength"), Mode("Halo")] },
        ],
        extra_fields: false,
    }
}

fn owner() -> ExtensionId {
    ExtensionId::new("org.example.glow").unwrap()
}

#[test]
fn repair_one_fault_at_a_time_even_at_zero() {
    for gain in [1., 0.] {
        let mut ops = reference().operations.to_vec();
        fn check<'a>(ops: &'a [Operation<'a>], gain: f32) -> Result<(), craft_ext_core::glow::GlowValidationError<'a>> {
            validate_recipe(&Declaration { operations: ops, ..reference() }, &owner(), gain)
        }
        ops[0].operands = &[Source, Float(0.9)];
        ops[1].version = 0;
        ops[2].operands = &ops[2].operands[..3];
        assert_eq!(check(&ops, gain), Err(Framing));
        ops[2] = reference().operations[2];
        assert_eq!(check(&ops, gain), Err(Unsupported { name: "blur", version: 0 }));
        ops[1].version = 1;
        assert_eq!(check(&ops, gain), Err(Threshold));
        ops[2].operands = &[Bright, Spread, Slot("strength"), Mode("Halo")];
        assert_eq!(check(&ops, gain), Err(Structure));
        ops[2] = reference().operations[2];
        assert_eq!(check(&ops, gain).unwrap_err().to_string(), "Expected bright threshold 0.8.");
        ops[0] = reference().operations[0];
        assert_eq!(check(&ops, gain), Ok(()));
    }
}

#[test]
fn all_headers_precede_structure_and_follow_identity() {
    let mut ops = reference().operations.to_vec();
    ops.swap(0, 1);
    ops.push(Operation { name: "smear", ..ops[0] });
    fn check<'a>(ops: &'a [Operation<'a>], id: &'static str) -> Result<(), craft_ext_core::glow::GlowValidationError<'a>> {
        validate_recipe(&Declaration { operations: ops, id, extra_fields: true, ..reference() }, &owner(), 0.)
    }
    assert_eq!(check(&ops, "org.other.glow"), Err(Identity));
    assert_eq!(check(&ops, reference().id), Err(Unknown { name: "smear", version: 1 }));
    ops[1].version = 2;
    assert_eq!(check(&ops, reference().id), Err(Unsupported { name: "bright", version: 2 }));
    ops[3].declared_len = usize::MAX;
    assert_eq!(check(&ops, "org.other.glow"), Err(Framing));
}

#[test]
fn only_ordered_nonempty_subsets_and_finite_gains() {
    for mask in 1..8 {
        let finishes: Vec<_> = FINISHES.iter().enumerate().filter(|(i, _)| mask & (1 << i) != 0).map(|(_, f)| *f).collect();
        assert_eq!(validate_recipe(&Declaration { finishes: &finishes, ..reference() }, &owner(), 0.5), Ok(()));
    }
    for finishes in [&[][..], &["exact", "exact"], &["PC255", "exact"], &["Exact"]] {
        assert_eq!(validate_recipe(&Declaration { finishes, ..reference() }, &owner(), 1.), Err(Finishes));
    }
    for gain in [f32::NAN, f32::INFINITY, -f32::EPSILON, 1. + f32::EPSILON] {
        assert_eq!(validate_recipe(&reference(), &owner(), gain), Err(Gain));
    }
}

#[test]
fn exact_operands_and_schema() {
    let mut ops = reference().operations.to_vec();
    let adjacent = [Source, Float(f32::from_bits(0x3f4cccce))];
    ops[0].operands = &adjacent;
    ops[1].operands = &[Bright, Float(24.)];
    let mut recipe = Declaration { operations: &ops, ..reference() };
    assert_eq!(validate_recipe(&recipe, &owner(), 0.), Err(Structure));
    ops[1].operands = &[Bright, Pixels(24.1)];
    recipe = Declaration { operations: &ops, ..reference() };
    recipe.strength.default = 0.;
    assert_eq!(validate_recipe(&recipe, &owner(), 0.), Err(Schema));
    recipe.strength.default = 1.;
    assert_eq!(validate_recipe(&recipe, &owner(), 0.), Err(Threshold));
    ops[0] = reference().operations[0];
    assert_eq!(validate_recipe(&Declaration { operations: &ops, ..reference() }, &owner(), 0.), Err(Sigma));
    ops[1] = reference().operations[1];
    ops[2].operands = &[Source, Spread, Slot("strength"), Mode("Other")];
    assert_eq!(validate_recipe(&Declaration { operations: &ops, ..reference() }, &owner(), 0.), Err(Light));
}

#[test]
fn frame_bounds_then_shape_then_private_id() {
    let reserved = ExtensionId::new("com.artcraft.glow").unwrap();
    let mut d = Declaration { id: reserved.as_str(), ..reference() };
    assert_eq!(validate_recipe(&d, &reserved, 1.), Err(Identity));
    d.shape = "Glow2";
    assert_eq!(validate_recipe(&d, &reserved, 1.), Err(Shape("Glow2")));
    let ops = [reference().operations[0]; 33];
    d.operations = &ops;
    assert_eq!(validate_recipe(&d, &reserved, 1.), Err(Framing));
    d.operations = &ops[..32];
    d.entry = "bad entry";
    assert_eq!(validate_recipe(&d, &reserved, 1.), Err(Framing));
}

#[test]
fn closed_structure() {
    for recipe in [
        Declaration { entry: "Glow", ..reference() },
        Declaration { inputs: 2, ..reference() },
        Declaration { outputs: 0, ..reference() },
        Declaration { extra_fields: true, ..reference() },
        Declaration { operations: &reference().operations[..2], ..reference() },
    ] {
        assert_eq!(validate_recipe(&recipe, &owner(), 0.), Err(Structure));
    }
    let mut ops = reference().operations.to_vec();
    ops.swap(0, 1);
    assert_eq!(validate_recipe(&Declaration { operations: &ops, ..reference() }, &owner(), 0.), Err(Structure));
    ops.swap(0, 1);
    ops[2].operands = &[Source, Spread, Slot("strength"), UnknownTag("Halo")];
    assert_eq!(validate_recipe(&Declaration { operations: &ops, ..reference() }, &owner(), 0.), Err(Structure));
}
