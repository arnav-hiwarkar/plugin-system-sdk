use super::super::{Designer, inspect};
use super::*;

fn recipe(key: &str) -> Tool {
    starter(key, "org.example.source").unwrap()
}

fn stack(tool: &mut Tool) -> &mut Finish {
    let Command::Finish(plan) = &mut tool.command else { panic!("expected a Finish tool") };
    plan
}

#[test]
fn composing_copies_settings_in_order_and_keeps_the_authors_identity() {
    let mut tool = new_tool().unwrap();
    tool.id = "org.example.portrait".into();
    tool.title = "Evening portrait".into();
    tool.version = [3, 2, 1];
    let original = tool.clone();
    let plan = stack(&mut tool);
    let mut matte = recipe("matte");
    let Command::Matte(m) = &mut matte.command else { unreachable!() };
    m.source = Source::Alpha;
    m.invert = true;
    m.limit_to_selection = false;
    Import::Matte.apply(plan, matte).unwrap();
    assert!(plan.matte.limit_to_selection && plan.matte.invert);
    assert_eq!(plan.matte.source, Source::Alpha);
    plan.retouch = None;
    Import::Retouch.apply(plan, recipe("retouch")).unwrap();
    let pair = recipe("curvestack");
    let Command::CurveStack(mut expected) = pair.command.clone() else { unreachable!() };
    Import::Replace.apply(plan, pair).unwrap();
    let single = recipe("curves");
    let Command::Curves(last) = single.command.clone() else { unreachable!() };
    expected.push(last);
    Import::Append.apply(plan, single).unwrap();
    assert_eq!(plan.adjustments, expected);
    assert_eq!(plan.outputs().unwrap().next(), Some(Output::Correction));
    assert!(!inspect(&tool).unwrap().status.enabled);
    assert_eq!(Tool::read(&serde_json::to_vec_pretty(&tool).unwrap()).unwrap(), tool);
    reset(stack(&mut tool)).unwrap();
    assert_eq!(tool, original);
}

#[test]
fn failed_imports_preserve_every_step() {
    let mut tool = new_tool().unwrap();
    let plan = stack(&mut tool);
    plan.adjustments.resize(3, Curves::default());
    let before = plan.clone();
    let mut wrong_source = recipe("matte");
    let Command::Matte(m) = &mut wrong_source.command else { unreachable!() };
    m.source = Source::ExistingMask;
    let mut wrong_destination = recipe("matte");
    let Command::Matte(m) = &mut wrong_destination.command else { unreachable!() };
    m.operation = Operation::CreateChannel;
    for (slot, source) in [
        (Import::Append, recipe("curvestack")),
        (Import::Replace, recipe("retouch")),
        (Import::Retouch, recipe("curves")),
        (Import::Matte, wrong_source),
        (Import::Matte, wrong_destination),
    ] {
        assert!(slot.apply(plan, source).is_err());
        assert_eq!(*plan, before);
    }
    Import::Append.apply(plan, recipe("curves")).unwrap();
    assert_eq!(plan.adjustments.len(), 4);
}

#[test]
fn retouch_only_round_trips_and_can_gain_curves_without_replacing_the_repair() {
    let mut tool = new_tool().unwrap();
    stack(&mut tool).adjustments.clear();
    let mut designer = Designer::from_tool(tool.clone());
    designer.edit_json().unwrap();
    designer.use_json().unwrap();
    assert_eq!(designer.tool, tool);
    let plan = stack(&mut designer.tool);
    Import::Append.apply(plan, recipe("curves")).unwrap();
    assert_eq!(plan.retouch, stack(&mut tool).retouch);
    assert!(designer.dirty());
    assert!(!inspect(&designer.tool).unwrap().status.enabled);
}
