use super::{Program, Source, Target};

fn parse(body: &str) -> super::Result<Program> {
    Program::parse(format!("craft.rgb.2\n{body}").as_bytes())
}

#[test]
fn original_register_program_still_repeats_and_preserves_alpha() {
    let p = Program::parse(b"craft.rgb.1\nrepeat 2\nv0 = mul v0 v0").unwrap();
    let input = [0.5, 0.6, 0.7, 0.3];
    let output = p.evaluate(input).unwrap();
    assert_eq!(output[0], input[0].powi(4));
    assert_eq!(output[1..], input[1..]);
    assert_eq!(p.assignments(), 2);
}

#[test]
fn branch_guards_invalid_math_and_uses_the_costlier_arm() {
    let p = parse("if r > 0\ng = 1/r\nelse\ng = 0\nend").unwrap();
    assert_eq!(p.assignments(), 3 + 3);
    assert_eq!(p.evaluate([0.0; 4]).unwrap()[1], 0.0);
    assert_eq!(p.evaluate([1.0; 4]).unwrap()[1], 1.0);
    for bad in ["r = sat(1/0)", "r = max(sqrt(-1), 0)", "r = exp(64*2)"] {
        assert!(parse(bad).unwrap().evaluate([1.0; 4]).is_err());
    }
}

#[test]
fn nested_loops_reinitialize_locals_and_preserve_outer_updates() {
    let p = parse(
        "let sum = 0
        repeat 3 i
            let x = i
            repeat 2 j
                x = x + j
            end
            sum = sum + x
        end
        r = sum/6
        g = 1-2*3/8
        b = -(g - 1)",
    )
    .unwrap();
    assert_eq!(p.assignments(), 1 + 3 * (1 + 1 + 2 * (1 + 3) + 3) + 3 + 7 + 4);
    assert_eq!(p.evaluate([0.0; 4]).unwrap(), [1.0, 0.25, 0.75, 0.0]);
}

#[test]
fn rejects_unbounded_or_ambiguous_source_before_work() {
    for body in [
        "repeat 64 i\nrepeat 64 j\nr = j\nend\nend",
        "repeat r i\nr = i\nend",
        "repeat 0 i\nr = i\nend",
        "repeat 65 i\nr = i\nend",
        "repeat 1 i\nr = i",
        "if r\ng = r\nelse\nend",
        "if r\nlet x = 2\nelse\ng = x\nend",
        "repeat 1 i\nr = i\nend\ng = i",
        "let r = 1",
        "let x = x",
        "r = 0\nend",
        "r = min(1)",
        "r = sin(1) extra",
        "r = load(0)",
        "r = 65",
        "r = 0\0",
    ] {
        assert!(parse(body).is_err(), "{body}");
    }
    assert!(parse(&format!("r = {}1", "-".repeat(1000))).is_err());
    assert!(parse(&format!("r = {}1", "1+".repeat(32))).is_err());
    assert!(parse(&format!("{}r = 0\n{}", "if r\n".repeat(9), "end\n".repeat(9))).is_err());
    assert!(parse(&format!("r = 0 #{}", "x".repeat(8192))).is_err());
    let exact = parse("repeat 64 i\nr = r+g+b+0\nend").unwrap();
    assert_eq!(exact.assignments(), 512);
    assert!(parse("repeat 64 i\nr = r+g+b+0\nend\ng = 0").is_err());
}

#[test]
fn examples_stay_in_range_and_change_the_generated_inputs() {
    let grid = Program::parse(include_bytes!("../../../../examples/bake/Pigment.rgb")).unwrap();
    let curve = Program::parse(include_bytes!("../../../../examples/bake/Spool.rgb")).unwrap();
    let axis = |i: usize| i as f32 / 16.0;
    let mut changed = false;
    for i in 0..Target::Grid.count() {
        let rgb = [axis(i % 17), axis(i / 17 % 17), axis(i / 289), 1.0];
        let out = grid.evaluate(rgb).unwrap();
        assert!(out.iter().all(|v| (0.0..=1.0).contains(v)));
        if rgb[0] == rgb[1] && rgb[1] == rgb[2] {
            assert_eq!(out, rgb);
        }
        changed |= out != rgb;
    }
    assert!(changed);
    for i in 0..17 {
        let t = axis(i);
        let out = curve.evaluate([t, t, t, 1.0]).unwrap();
        assert!(out.iter().all(|v| (0.0..=1.0).contains(v)));
        assert!(((out[0] - 0.5).hypot(out[1] - 0.5) - 0.46 * (1.0 - t)).abs() < 1e-5);
    }
}

#[test]
fn review_keeps_the_chosen_bytes_and_honors_preflight_cancellation() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let source = b"craft.rgb.2\nr = 1-r";
    std::fs::write(file.path(), source).unwrap();
    let review = Source::read(file.path()).unwrap();
    std::fs::write(file.path(), b"invalid").unwrap();
    assert_eq!(review.text().as_bytes(), source);
    assert!(matches!(review.bake(Target::Grid, "studio.example.test", || false), Err(e) if e.contains("Cancelled")));
}

#[test]
fn indexed_storage_is_local_to_each_block_entry_and_sample() {
    let p = parse(
        "let a[2]
         repeat 2 i
             let scratch[1]
             a[i == 1] = scratch[0] + i
             scratch[0] = 5
         end
         let pick[1]
         pick[0] = r
         g = a[pick[0]]
         if r
             a[0] = 1
         end
         b = a[0]",
    )
    .unwrap();
    for r in [1., 0., 1.] {
        assert_eq!(p.evaluate([r, 0., 0., 0.75]).unwrap(), [r, r, r, 0.75]);
    }
    let p = parse("let a[1]\nif r\na[0] = 1\nend\ng = a[0]").unwrap();
    assert_eq!(p.evaluate([1.; 4]).unwrap()[1], 1.);
    assert_eq!(p.evaluate([0.; 4]).unwrap()[1], 0.);
}

#[test]
fn arrays_charge_storage_indexing_and_loop_work() {
    let p = parse("let a[2]\na[1-r] = g+b\nb = a[r]").unwrap();
    assert_eq!(p.assignments(), 2 + 3 + 3 + 1 + 2);
    let exact = "repeat 64 i\nlet a[4]\na[0] = i\nend";
    assert_eq!(parse(exact).unwrap().assignments(), 512);
    assert!(parse(&format!("{exact}\nr = 0")).is_err());
    let p = parse("let a[29]\na[28] = 1\nr = a[28]").unwrap();
    assert_eq!(p.evaluate([0.; 4]).unwrap()[0], 1.);
    assert!(parse("if r\nlet a[29]\nelse\nlet a[29]\nend\nlet b2[29]").is_ok());
}

#[test]
fn invalid_array_shapes_names_and_expressions_fail_review() {
    for body in [
        "let a[0]",
        "let a[-1]",
        "let a[30]",
        "let a[18446744073709551615]",
        "let a[r]",
        "let a[1.5]",
        "let a[29]\nlet x = 1",
        "let a[29]\nrepeat 1 i\nr = i\nend",
        "let a[2]\nlet a = 0",
        "let r[2]",
        "let a[2]\nif r\nlet a[1]\nend",
        "if r\nlet a[2]\nend\nr = a[1]",
        "let a[1]\nr = a",
        "let a[1]\na = 0",
        "r[0] = 0",
        "b = r[1]",
        "let a[1]\na[] = 1",
        "let a[1]\nr = a[0",
        "let a[1]\na[0][0] = 1",
        "let a[1] = 0",
    ] {
        assert!(parse(body).is_err(), "{body}");
    }
    assert!(parse(&format!("let a[1]\nr = {}0{}", "a[".repeat(17), "]".repeat(17))).is_err());
    assert!(parse(&format!("let a[1]\nr = {}0", "a[0]+".repeat(22))).is_err());
}

#[test]
fn only_executed_indices_must_be_finite_whole_and_in_bounds() {
    for index in ["-1", "0.5", "2", "64*64", "1/0", "sqrt(-1)"] {
        for statement in [format!("a[{index}] = 1"), format!("r = a[{index}]")] {
            let p = parse(&format!("let a[2]\nlet adjacent = 0\nif g\n{statement}\nend")).unwrap();
            assert_eq!(p.evaluate([0.; 4]).unwrap(), [0.; 4]);
            let error = p.evaluate([1.; 4]).unwrap_err();
            assert_eq!(p.evaluate([1.; 4]).unwrap_err(), error);
        }
    }
}

#[test]
fn midtone_moves_each_grid_channel_halfway_to_the_median() {
    let p = Program::parse(include_bytes!("../../../../examples/bake/MidTone.rgb")).unwrap();
    assert_eq!(p.assignments(), 123);
    for i in 0..Target::Grid.count() {
        let rgb = [i % 17, i / 17 % 17, i / 289].map(|v| v as f32 / 16.);
        let [r, g, b] = rgb;
        let median = r + g + b - r.min(g).min(b) - r.max(g).max(b);
        let [x, y, z] = rgb.map(|c| (c + median) / 2.);
        assert_eq!(p.evaluate([r, g, b, 1.]).unwrap(), [x, y, z, 1.]);
    }
}
