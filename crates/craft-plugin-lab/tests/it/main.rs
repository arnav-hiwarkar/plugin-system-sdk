use craft_plugin_lab::{
    beacon,
    dialogue::{self, Angle, Cut, WINDOW, propose},
    mend,
};

#[test]
fn moving_peak_and_changing_coverage_control_even_the_halo() {
    let mut prior = (6, 9);
    for x in [6, 11, 16] {
        let mut frame = vec![[0.0, 0.0, 0.0, 1.0]; 40 * 20];
        let i = 9 * 40 + x;
        frame[i] = [1.0; 4];
        frame[39] = [8.0, 8.0, 8.0, 1.0];
        let mut mask = vec![0; frame.len()];
        mask[i] = 255;
        mask[i + 6] = 128;
        let result = beacon::follow(40, &frame, &mask, prior).unwrap();
        assert_eq!(result, beacon::follow(40, &frame, &mask, prior).unwrap());
        assert_eq!(result.center, (x, 9));
        assert!(result.pixels[i][0] > frame[i][0]);
        let full = beacon::follow(40, &frame, &vec![255; frame.len()], prior).unwrap();
        assert!(full.pixels[i + 6][0] > 0.0);
        assert_eq!(result.pixels[i + 6][0], full.pixels[i + 6][0] * (128.0 / 255.0));
        for j in 0..mask.len() {
            if mask[j] == 0 {
                assert_eq!(result.pixels[j], frame[j]);
            }
        }
        prior = result.center;
    }
}

#[test]
fn lost_and_invalid_frames_refuse() {
    let frame = [[0.0, 0.0, 0.0, 1.0]; 9];
    assert_eq!(beacon::follow(3, &frame, &[255; 9], (0, 0)), Err(beacon::Refusal::Lost));
    assert_eq!(beacon::follow(3, &frame, &[], (0, 0)), Err(beacon::Refusal::Layout));
    assert_eq!(beacon::follow(3, &[[f32::NAN; 4]; 9], &[0; 9], (0, 0)), Err(beacon::Refusal::InvalidColor));
}

#[test]
fn interruptions_reset_evidence_and_short_shots_are_suppressed() {
    let mut left = Vec::new();
    let mut right = Vec::new();
    for c in b"RRTR RRRTLLLLRRRRRLLLLL" {
        for i in 0..WINDOW {
            let wave = if i % 2 == 0 { i16::MIN } else { i16::MAX };
            left.push(if matches!(c, b'L' | b'T') { wave } else { 0 });
            right.push(if matches!(c, b'R' | b'T') { wave } else { 0 });
        }
    }
    let mix: Vec<_> = (0..left.len()).map(|i| i as i16).collect();
    let plan = propose(&left, &right, &mix).unwrap();
    assert!(std::ptr::eq(plan.master, mix.as_slice()));
    assert_eq!(
        plan.video,
        [
            Cut { sample: 0, angle: Angle::Left },
            Cut { sample: 8 * WINDOW, angle: Angle::Right },
            Cut { sample: 13 * WINDOW, angle: Angle::Left },
            Cut { sample: 18 * WINDOW, angle: Angle::Right }
        ]
    );
    assert_eq!(plan, propose(&left, &right, &mix).unwrap());
    assert_eq!(propose(&left, &right, &mix[1..]), Err(dialogue::Refusal::Sync));
    assert_eq!(propose(&[], &[], &[]), Err(dialogue::Refusal::Duration));
}

#[test]
fn texture_match_ignores_all_damage_and_preserves_every_other_byte() {
    let clean: Vec<_> = (0..32 * 18).map(|i| [(i % 4 * 40) as u8, (i / 32 * 9) as u8, 55]).collect();
    let damaged: Vec<_> = (0..clean.len()).map(|i| i % 32 == 16 || i % 32 == 12).collect();
    let selected: Vec<_> = (0..clean.len()).map(|i| i % 32 >= 14 && (2..16).contains(&(i / 32))).collect();
    let mut scan = clean.clone();
    for (p, &bad) in scan.iter_mut().zip(&damaged) {
        if bad {
            *p = [255; 3];
        }
    }
    let output = mend::repair(32, &scan, &damaged, &selected).unwrap();
    for i in 0..clean.len() {
        assert_eq!(output[i], if selected[i] { clean[i] } else { scan[i] });
    }
    assert_eq!(output, mend::repair(32, &scan, &damaged, &selected).unwrap());
}

#[test]
fn refuses_unrecoverable_or_excessive_damage() {
    assert_eq!(mend::repair(3, &[[0; 3]; 9], &[true; 9], &[true; 9]), Err(mend::Refusal::NoDonor(0)));
    assert_eq!(mend::repair(65, &[[0; 3]; 4225], &[true; 4225], &[true; 4225]), Err(mend::Refusal::TooMuchDamage));
}

#[test]
fn early_lead_waits_for_hold_and_a_late_tie_breaks_the_return_streak() {
    let mut left = vec![0; WINDOW * 16];
    let mut right = vec![2000; WINDOW * 16];
    left[5 * WINDOW..].fill(2000);
    right[5 * WINDOW..].fill(0);
    right[7 * WINDOW..8 * WINDOW].fill(2000);
    let mix = vec![300; left.len()];
    let plan = propose(&left, &right, &mix).unwrap();
    assert_eq!(
        plan.video,
        [Cut { sample: 0, angle: Angle::Left }, Cut { sample: 5 * WINDOW, angle: Angle::Right }, Cut { sample: 11 * WINDOW, angle: Angle::Left }]
    );
    let end = WINDOW * 15;
    assert_eq!(propose(&left[..end], &right[..end], &mix[..end]).unwrap().video, plan.video[..2]);
}

#[test]
fn only_clean_full_patches_can_supply_an_edge_pixel() {
    let mut scan = [[30, 60, 90]; 25];
    scan[0] = [0; 3];
    let mut damage = [false; 25];
    damage[0] = true;
    let mut selected = [false; 25];
    selected[0] = true;
    assert_eq!(mend::repair(5, &scan, &damage, &selected).unwrap()[0], [30, 60, 90]);
    damage[12] = true;
    assert_eq!(mend::repair(5, &scan, &damage, &selected), Err(mend::Refusal::NoDonor(0)));
}

#[test]
fn one_pressure_pack_controls_portrait_detail_and_tracked_light() {
    use craft_brush_pack::{EXAMPLE_PACK, Mask, Pack, StrokePoint};
    use craft_plugin_lab::portrait::Retouch;
    let pack = Pack::load(EXAMPLE_PACK, &["mask.paint", "input.pressure"]).unwrap();
    let brush = pack.brush("soft-airbrush").unwrap();
    let mut mask = Mask::new(32, 32).unwrap();
    let stroke = [StrokePoint { x: 12., y: 16., pressure: 0.35 }, StrokePoint { x: 20., y: 16., pressure: 1. }];
    brush.paint(&mut mask, &stroke).unwrap();

    let image: Vec<_> = (0..1024).map(|i| if i % 2 == 0 { [80; 3] } else { [200; 3] }).collect();
    let mut photo = Retouch::separate(32, &image, 2).unwrap();
    photo.set_mask(mask.data()).unwrap();
    photo.set_gains(0.0, 1.0).unwrap();
    let retouched = photo.recompose();
    let mut frame = vec![[0., 0., 0., 1.]; 1024];
    let center = 16 * 32 + 16;
    frame[center] = [1.; 4];
    let light = beacon::follow(32, &frame, mask.data(), (16, 16)).unwrap();
    assert_ne!(retouched[center], image[center]);
    assert!(light.pixels[center][0] > frame[center][0]);
    for (i, &coverage) in mask.data().iter().enumerate() {
        if coverage == 0 {
            assert_eq!(retouched[i], image[i]);
            assert_eq!(light.pixels[i], frame[i]);
        }
    }
}

#[test]
fn portrait_equal_inputs_agree_at_step_edges_and_omit_unselected_thumbnail_pixels() {
    use craft_field::{Field, Node::*};
    use craft_plugin_lab::portrait::{Pass, Selection};
    let input = vec![[3, 3, 3, 255], [55, 24, 18, 255], [73, 73, 73, 255], [7, 7, 7, 255]];
    for node in [Source, Reference, SecondReference] {
        let mut held = Selection::from_rgba8(2, input.clone(), vec![255, 0, 255, 255]).unwrap();
        let mut nodes = vec![Original];
        if node != Source {
            nodes.push(Reference);
            held = held.with_reference(input.clone()).unwrap();
        }
        if node == SecondReference {
            held = held.with_second_reference(input.iter().map(|&[r, g, b, _]| [r, g, b, 91]).collect()).unwrap();
        }
        let i = nodes.len() as u8;
        nodes.extend([node, Step(i, 0), Step(0, i), Min(i + 1, i + 2)]);
        let pass = Pass { radius: 1, tone_gain: 1.0, detail_gain: 1.0, field: Some(Field { version: 12, nodes }) };
        let out = held.render(&pass, None, None, || false).unwrap();
        assert_eq!(out.rgb, [[255; 3], [55, 24, 18], [255; 3], [255; 3]]);
        assert_eq!(&out.before[4..8], &[0; 4]);
        assert_eq!(&out.thumbnail[4..8], &[0; 4]);
    }
}

#[test]
fn dialogue_only_retains_an_authorized_envelope_and_restores_both_edges() {
    use craft_field::{Field, Node::*};
    let samples = 10 * WINDOW;
    let wave = vec![0.45; samples];
    let mic = dialogue::Levels::read([&wave, &wave], samples).unwrap();
    let mut tracks = dialogue::Tracks::new(samples).unwrap();
    tracks.append([mic, mic]).unwrap();
    let f = Field { version: 4, nodes: vec![Constant([1.0; 3]), Constant([1.0, 0.0, 1.0]), Constant([0.75, 0.0, 0.0]), Outputs(0, 1, 2)] };
    let picture = tracks.analyze(5, 2, 3.0, Some(&f), false, || false).unwrap();
    assert!(picture.automation.is_none());
    let both = tracks.analyze(5, 2, 3.0, Some(&f), true, || false).unwrap();
    assert_eq!(picture.cuts, both.cuts);
    let (first, votes) = tracks.analyze_for_review(5, 2, 3.0, Some(&f), true, || false).unwrap();
    assert_eq!(first.cuts, both.cuts);
    assert_eq!(votes.retune(6, 1, 1.0, || false).unwrap(), tracks.detect(6, 1, 1.0, Some(&f), || false).unwrap());
    assert!(votes.retune(6, 1, 1.0, || true).is_err());
    let model = both.automation.unwrap();
    let range = 13..samples - 21;
    let keys = model.keys(range.clone(), -45.0, 12.0, || false).unwrap();
    assert_eq!(keys.first().map(|k| (k.sample, k.reduction_db)), Some((13, 0.0)));
    assert_eq!(keys.last().map(|k| (k.sample, k.reduction_db)), Some((range.end - 1, 0.0)));
    assert!(keys.windows(2).all(|w| w[0].sample < w[1].sample));
    assert!(keys.iter().any(|k| k.reduction_db == 9.0));
    assert!(model.keys(range, -45.0, 12.0, || true).is_err());
    assert!(model.keys(0..samples + 1, -45.0, 12.0, || false).is_err());
}
