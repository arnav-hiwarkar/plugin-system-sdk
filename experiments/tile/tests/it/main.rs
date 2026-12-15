use craft_tile_preview::{Kernel, Refusal};
use std::cell::Cell;

fn program(body: &str, pages: u32) -> Kernel {
    let module = format!(
        r#"(module
        (memory (export "memory") {pages})
        (func (export "craft_tile_ptr_v1") (result i32) i32.const 0)
        (func (export "craft_tile_run_v1") (param i32 i32) (result i32) {body}))"#
    );
    Kernel::compile(&wat::parse_str(module).unwrap()).unwrap()
}

const TILE: [[f32; 4]; 1] = [[0.5, 0.25, 0.0, 0.5]];

#[test]
fn denied_or_over_budget_never_fetches_an_image() {
    let k = program("i32.const 1", 1);
    assert_eq!(k.preview(1, 1, || false, || panic!()), Err(Refusal::Stale));
    assert_eq!(k.preview(65, 1, || true, || panic!()), Err(Refusal::Layout));
    assert_eq!(program("i32.const 1", 33).preview(1, 1, || true, || panic!()), Err(Refusal::Execution));
}

#[test]
fn custom_math_has_no_imports_and_must_terminate() {
    let imported = wat::parse_str(r#"(module (import "host" "clock" (func)))"#).unwrap();
    assert!(matches!(Kernel::compile(&imported), Err(Refusal::Imports)));
    let endless = program("(loop br 0) i32.const 1", 1);
    assert_eq!(endless.preview(1, 1, || true, || &TILE), Err(Refusal::Execution));
}

#[test]
fn private_result_is_all_or_nothing() {
    let apply = |code| program(code, 1).preview(1, 1, || true, || &TILE);
    assert_eq!(apply("i32.const 0"), Err(Refusal::Declined));
    assert_eq!(apply("i32.const 0 f32.const nan f32.store i32.const 1"), Err(Refusal::Colour));
    assert_eq!(apply("i32.const 12 f32.const 1 f32.store i32.const 1"), Err(Refusal::Colour));
    assert_eq!(apply("i32.const 0 f32.const 0.125 f32.store i32.const 1").unwrap(), [[0.125, 0.25, 0., 0.5]]);
    assert_eq!(TILE[0][0], 0.5);
}

#[test]
fn revoked_after_fetch_drops_the_result_and_reuse_starts_clean() {
    let k = program("i32.const 128 i32.load if i32.const 0 return end i32.const 128 i32.const 1 i32.store i32.const 1", 1);
    let current = Cell::new(true);
    assert_eq!(
        k.preview(
            1,
            1,
            || current.get(),
            || {
                current.set(false);
                &TILE
            }
        ),
        Err(Refusal::Stale)
    );
    for _ in 0..2 {
        assert_eq!(k.preview(1, 1, || true, || &TILE).unwrap(), TILE);
    }
}
