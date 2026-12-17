use crate::optics::{FullFrameReason, Optics, Pass, Primaries, Region, Stack};

fn stack(passes: Vec<Pass>) -> Stack {
    Optics { version: 7, passes }.bind(None, 1., 1., 1.).unwrap()
}

fn rect(x: usize, y: usize, w: usize, h: usize) -> Region {
    Region::new([x, y], [w, h]).unwrap()
}

fn crt(split: u8) -> Pass {
    Pass::Crt { pitch: 4, scan: 0.5, grille: 0.5, split }
}

fn kernel() -> Pass {
    Pass::Kernel { weights: [0., 0., 0., 1., 0., 0., 0., 0., 0.], amount: 1., gain: 1., bias: 0. }
}

#[test]
fn asymmetric_support_reverses_and_clips_at_the_original_edge() {
    let s = stack(vec![kernel(), crt(3)]);
    let r = rect(7, 3, 1, 1);
    let size = [16, 8];
    assert_eq!(s.required_input(size, 0.5, r).unwrap().bounds, rect(4, 3, 6, 1));
    assert_eq!(s.affected_output(size, 0.5, r).unwrap().bounds, rect(5, 3, 6, 1));
    assert_eq!(s.required_input(size, 2., rect(0, 0, 1, 1)).unwrap().bounds, rect(0, 0, 7, 1));
    assert_eq!(s.required_input(size, 2., rect(15, 7, 3, 2)).unwrap().bounds, rect(8, 7, 8, 1));
}

#[test]
fn crop_with_accumulated_neighbors_matches_the_complete_plane() {
    let s = stack(vec![kernel(), Pass::Outline { threshold: 0., softness: 1., gain: 1., tint: [1.; 3] }]);
    let read = |x: usize, y: usize| [x as f32 / 16., y as f32 / 16., 0., 1.];
    let full = s.render(13, 9, 1., Primaries::Rec709, |i| read(i % 13, i / 13), || false).unwrap();
    for output in [rect(5, 3, 3, 2), rect(0, 7, 3, 2)] {
        let plan = s.required_input([13, 9], 1., output).unwrap();
        let Region { min: [x, y], end: [right, bottom] } = plan.with_history;
        let width = right - x;
        assert!(width < 13);
        let crop = s.render(width, bottom - y, 1., Primaries::Rec709, |i| read(x + i % width, y + i / width), || false).unwrap();
        for j in output.min[1]..output.end[1] {
            for i in output.min[0]..output.end[0] {
                assert_eq!(full[j * 13 + i], crop[(j - y) * width + i - x]);
            }
        }
    }
}

#[test]
fn scaled_glow_contains_every_lit_pixel_and_reaches_its_edge() {
    let s = stack(vec![Pass::Bloom { radius: 5, threshold: 0., knee: 0., gain: 1., tint: [1.; 3] }]);
    let emitter = rect(12, 12, 1, 1);
    for (scale, radius) in [(0.5, 3), (2., 10)] {
        let extent = s.affected_output([25, 25], scale, emitter).unwrap();
        let result = s.render(25, 25, scale, Primaries::Rec709, |i| if i == 312 { [1.; 4] } else { [0., 0., 0., 1.] }, || false).unwrap();
        assert_eq!(extent.bounds, rect(12 - radius, 12 - radius, 2 * radius + 1, 2 * radius + 1));
        assert_eq!(extent.with_history.end, [25; 2]);
        assert_eq!(s.required_input([25, 25], scale, emitter).unwrap().with_history.min, [0; 2]);
        for (i, pixel) in result.iter().enumerate() {
            let inside = [i % 25, i / 25].into_iter().all(|n| n.abs_diff(12) <= radius);
            assert_eq!(pixel[0] > 0., inside);
        }
    }
}

#[test]
fn reverse_walk_names_the_first_unbounded_dependency() {
    let s = stack(vec![
        Pass::Lens { bend: 0.5, fringe: 0., shade: 0. },
        Pass::Diffusion { radius: 2, threshold: 0., knee: 0., gain: 1., tint: [1.; 3], perceptual: false },
    ]);
    let r = rect(2, 3, 1, 1);
    let input = s.required_input([16, 8], 1., r).unwrap();
    assert_eq!(input.fallback, Some(FullFrameReason::RecursiveDiffusion(1)));
    assert_eq!(input.bounds, rect(0, 0, 16, 8));
    assert_eq!(s.affected_output([16, 8], 1., r).unwrap().fallback, Some(FullFrameReason::LensDisplacement(0)));
    assert_eq!(s.with_strength(0.).unwrap().required_input([16, 8], 1., r).unwrap().bounds, r);
}

#[test]
fn pointwise_crops_and_invalid_requests() {
    let s = stack(vec![crt(1), Pass::Grain { amount: 0.1, chroma: 0.2, cell: 3, seed: 0 }, Pass::Lens { bend: 0., fringe: 0., shade: 0.5 }]);
    let r = rect(4, 3, 2, 2);
    assert_eq!(s.required_input([8, 8], 0.25, r).unwrap().with_history, r);
    assert!(Region::new([usize::MAX, 0], [1, 1]).is_none());
    assert!(s.required_input([8, 8], 1., rect(8, 1, 1, 1)).is_err());
    assert!(s.required_input([usize::MAX, 8], 1., r).is_err());
    for scale in [0., f32::NAN, f32::INFINITY] {
        assert!(s.required_input([8, 8], scale, r).is_err());
    }
}

#[test]
fn aperture_keeps_horizontal_prefix_history_and_limits_the_scaled_radius() {
    let s = stack(vec![Pass::Aperture { radius: 8, threshold: 0., knee: 0., gain: 1., tint: [1.; 3], blades: 0, angle: 0., aspect: 1. }]);
    let center = rect(120, 120, 1, 1);
    let small = s.required_input([241; 2], 0.01, center).unwrap();
    assert_eq!(small.bounds, rect(119, 119, 3, 3));
    assert_eq!(small.with_history, rect(0, 119, 122, 3));
    let large = s.affected_output([241; 2], f32::MAX, center).unwrap();
    assert_eq!(large.bounds, rect(24, 24, 193, 193));
    assert_eq!(large.with_history, rect(24, 24, 217, 193));
}
