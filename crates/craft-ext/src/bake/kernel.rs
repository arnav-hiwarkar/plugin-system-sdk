use super::{Draft, Result, wire};
use craft_plugin_review::{
    Settings,
    recipe::{
        Recipe,
        optics::{Optics, Pass},
    },
};

fn weights(reply: &[u8]) -> Result<[f32; 9]> {
    let mut weights = [0.0; 9];
    if reply.len() != weights.len() * 12 {
        return Err("Expected nine kernel samples.");
    }
    for (weight, rgb) in weights.iter_mut().zip(reply.as_chunks::<12>().0) {
        let positive = wire::sample(&rgb[..4])?;
        let negative = wire::sample(&rgb[4..8])?;
        let scale = wire::sample(&rgb[8..])?;
        *weight = (positive - negative) * (1.0 + 15.0 * scale);
    }
    let norm = weights.iter().map(|v| v.abs()).sum::<f32>();
    if norm == 0.0 || norm > 16.0 {
        return Err("Use a nonzero kernel with absolute weights totaling at most 16.");
    }
    Ok(weights)
}

pub(super) fn decode(domain: wire::Domain, reply: &[u8]) -> Result<Vec<[f32; 9]>> {
    if !matches!(domain, wire::Domain::Kernel | wire::Domain::Stack(_)) || reply.len() != domain.count() * 12 {
        return Err("Expected one complete kernel per stage.");
    }
    let kernels = reply.as_chunks::<{ 9 * 12 }>().0.iter().map(|chunk| weights(chunk)).collect::<Result<Vec<_>>>()?;
    if kernels.len() > 1 {
        let mut total = 0.0;
        let mut gain = 1.0;
        for taps in &kernels {
            let norm = taps.iter().map(|v| f64::from(v.abs())).sum::<f64>();
            total += norm;
            gain *= norm;
            if total > 16.0 || gain > 16.0 {
                return Err("Keep both summed and multiplied absolute kernel norms at most 16 through every stage.");
            }
        }
    }
    Ok(kernels)
}

pub(super) fn draft(id: &str, kernels: Vec<[f32; 9]>) -> std::result::Result<Draft, String> {
    let grade = Settings::Grade { contrast: 1.0, saturation: 1.0, strength: 1.0 };
    let mut draft = Draft::from(Recipe::new(id, [1, 0, 0], grade)?);
    let count = kernels.len();
    let passes = kernels.into_iter().map(|weights| Pass::Kernel { weights, amount: 1.0, gain: 1.0, bias: 0.0 }).collect();
    draft.optics = Some(Optics { version: 2, passes });
    let mut panel = draft.with_optical_panel()?;
    // Optical panel labels start with the one-based pass for stacked filters.
    // Keep the controls together even on narrow editor inspectors.
    if count > 1 {
        for (label, style) in &mut panel.layout {
            let (pass, _) = label.split_once(' ').ok_or("Missing generated kernel pass number.")?;
            style.tab = format!("Pass {pass}");
            style.section.clear();
        }
        panel.recipe()?;
    }
    Ok(panel)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bake::{Program, Source, Target, command, wire::Domain};

    fn evaluate(source: &[u8]) -> [f32; 9] {
        let program = Program::parse(source).unwrap();
        let mut bytes = Vec::new();
        for point in Domain::Kernel.plane(0) {
            let pixel = program.evaluate(point).unwrap();
            for word in &pixel[..3] {
                bytes.extend(word.to_le_bytes());
            }
        }
        weights(&bytes).unwrap()
    }

    #[test]
    fn examples_preserve_flat_fields_and_change_detail_in_opposite_directions() {
        let soft = evaluate(include_bytes!("../../../../examples/bake/Feather.rgb"));
        let sharp = evaluate(include_bytes!("../../../../examples/bake/Chisel.rgb"));
        assert!(soft.iter().all(|v| *v > 0.0));
        assert!(soft[4] > soft[1] && soft[1] > soft[0]);
        assert!(sharp[3] < 0.0 && sharp[5] == sharp[3] && sharp[1] == 0.0 && sharp[7] == 0.0);
        assert!(soft[4] < 1.0 && sharp[4] > 1.0);
        for (taps, softens) in [(soft, true), (sharp, false)] {
            assert!((taps.iter().sum::<f32>() - 1.0).abs() < 1e-6);
            let draft = draft("studio.example.optical", vec![taps]).unwrap();
            let reopened = Draft::read(&draft.source().unwrap()).unwrap();
            let recipe = reopened.recipe().unwrap();
            assert!(!recipe.sliders.is_empty());
            let stack = recipe.optics.as_ref().unwrap().bind(recipe.field.as_ref(), 1.0, 1.0, 1.0).unwrap();
            assert_eq!(stack.passes(), &[Pass::Kernel { weights: taps, amount: 1.0, gain: 1.0, bias: 0.0 }]);
            let input = |i: usize| [if i == 4 { 0.5 } else { 0.25 }, 0.25, 0.0, 1.0];
            let rendered = stack.render(3, 3, 1.0, craft_plugin_review::recipe::optics::Primaries::Rec709, input, || false).unwrap();
            assert!(if softens { rendered[4][0] < input(4)[0] } else { rendered[4][0] > input(4)[0] });
            assert!(rendered.iter().all(|pixel| (pixel[1] - 0.25).abs() < 1e-6 && pixel[3] == 1.0));
            recipe.pack().unwrap();
        }
    }

    #[test]
    fn positive_y_points_down_and_x_runs_fastest() {
        let taps = evaluate(b"craft.rgb.2\nr = (r == 0) * (g == 1)\ng = 0");
        assert_eq!(taps[6], 1.0);
        assert_eq!(taps.iter().sum::<f32>(), taps[6]);
    }

    #[test]
    fn refuses_incomplete_invalid_empty_and_excessive_replies() {
        let mut bytes = [0u8; 108];
        assert!(weights(&bytes).is_err());
        bytes[..4].copy_from_slice(&1f32.to_le_bytes());
        assert!(weights(&bytes).is_ok());
        assert!(weights(&bytes[..107]).is_err());
        assert!(weights(&[0; 109]).is_err());
        for v in [f32::NAN, f32::INFINITY, -0.1, 1.1] {
            bytes[104..].copy_from_slice(&v.to_le_bytes());
            assert!(weights(&bytes).is_err());
        }
        bytes[104..].copy_from_slice(&1f32.to_le_bytes());
        bytes[96..100].copy_from_slice(&1f32.to_le_bytes());
        assert!(weights(&bytes).is_err());
    }

    #[test]
    fn kernel_requires_its_own_grant_and_honors_cancellation() {
        let id = "studio.example.feather";
        let file = "examples/bake/Feather.rgb";
        for args in [vec![file, "--id", id], vec![file, "--allow-generated-kernel", "--allow-generated-grid", "--id", id]] {
            assert!(command(&args, |_| unreachable!(), |_, _, _| unreachable!()).is_err());
        }
        command(
            &[file, "--allow-generated-kernel", "--id", id],
            |_| unreachable!(),
            |_, _, target| {
                assert!(target == Target::Kernel);
                let source = Source::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(file).as_path())?;
                assert!(matches!(source.bake(target, id, || false), Err(e) if e.contains("Cancelled")));
                Ok(())
            },
        )
        .unwrap();
    }
}

#[cfg(test)]
mod stack_tests {
    use super::*;
    use crate::bake::{Program, Source, Stages, Target, command, wire::Domain};

    fn samples(source: &[u8], n: Stages) -> Vec<u8> {
        let p = Program::parse(source).unwrap();
        let mut reply = Vec::new();
        for z in 0..n as usize {
            for input in Domain::Stack(n).plane(z) {
                for value in &p.evaluate(input).unwrap()[..3] {
                    reply.extend(value.to_le_bytes());
                }
            }
        }
        reply
    }

    #[test]
    fn stack_round_trip_preserves_stage_order_controls_and_spatial_response() {
        let source = include_bytes!("../../../../examples/bake/CrossGrain.rgb");
        let domain = Domain::Stack(Stages::Two);
        let taps = decode(domain, &samples(source, Stages::Two)).unwrap();
        assert!(taps[0][1] > 0.0 && taps[1][3] < 0.0);
        let baked = draft("studio.example.crossgrain", taps.clone()).unwrap();
        let recipe = Draft::read(&baked.source().unwrap()).unwrap().recipe().unwrap();
        let package = recipe.pack().unwrap();
        assert!(!craft_plugin_review::Review::default().import(&package).unwrap().enabled);
        assert_eq!(recipe.controls().unwrap().len(), 6);
        for pass in 1..=2 {
            for name in ["Amount", "Gain", "Lift"] {
                let style = &recipe.layout[&format!("{pass} {name}")];
                assert_eq!(style.tab, format!("Pass {pass}"));
                assert!(style.section.is_empty());
            }
        }
        let stack = recipe.optics.as_ref().unwrap().bind(recipe.field.as_ref(), 1.0, 1.0, 1.0).unwrap();
        assert_eq!(stack.passes().len(), taps.len());
        for (pass, expected) in stack.passes().iter().zip(taps) {
            assert_eq!(*pass, Pass::Kernel { weights: expected, amount: 1., gain: 1., bias: 0. });
        }
        let input = |i: usize| [if i == 12 { 0.75 } else { 0.25 }, 0.25, 0., 1.];
        let pixels = stack.render(5, 5, 1., craft_plugin_review::recipe::optics::Primaries::Rec709, input, || false).unwrap();
        // Only the composition reaches a diagonal neighbor of the impulse.
        assert!(pixels[6][0] < input(6)[0] && pixels[7][0] > input(7)[0]);
        assert!(pixels.iter().all(|p| (p[1] - 0.25).abs() < 1e-6 && p[3] == 1.));
    }

    #[test]
    fn four_rotations_pack_and_reach_distinct_neighbors() {
        let source = include_bytes!("../../../../examples/bake/TurningBlur.rgb");
        let taps = decode(Domain::Stack(Stages::Four), &samples(source, Stages::Four)).unwrap();
        for (kernel, index) in taps.iter().zip([3usize, 0, 1, 2]) {
            assert!(kernel[index] > 0. && kernel[8 - index] > 0.);
            assert_eq!(kernel.iter().sum::<f32>(), 1.);
        }
        draft("studio.example.turning", taps).unwrap().recipe().unwrap().pack().unwrap();
    }

    #[test]
    fn stack_rejects_wrong_size_invalid_last_stage_and_combined_norms() {
        let domain = Domain::Stack(Stages::Three);
        let mut bytes = samples(b"craft.rgb.2\nr = (r == 0.5) * (g == 0.5)\ng = 0\nb = 0", Stages::Three);
        assert!(decode(domain, &bytes).is_ok());
        assert!(decode(Domain::Stack(Stages::Two), &bytes).is_err());
        assert!(decode(domain, &bytes[1..]).is_err());
        bytes[216..].fill(0);
        assert!(decode(domain, &bytes).is_err());
        bytes[216..220].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(decode(domain, &bytes).is_err());
        for gains in [[16., 0.5, 0.5], [5., 4., 0.5]] {
            bytes.fill(0);
            for (stage, gain) in bytes.as_chunks_mut::<108>().0.iter_mut().zip(gains) {
                stage[..4].copy_from_slice(&f32::min(gain, 1.).to_le_bytes());
                stage[8..12].copy_from_slice(&((gain - 1.).max(0.) / 15.).to_le_bytes());
            }
            assert!(decode(domain, &bytes).is_err());
        }
    }

    #[test]
    fn stack_needs_a_count_and_checks_work_and_cancellation_before_spawn() {
        let flag = "--allow-generated-kernel-stack";
        let id = "studio.example.stack";
        for count in ["1", "5", "02", "-1", "2.0", ""] {
            assert!(command(&["in.rgb", flag, count, "--id", id], |_| unreachable!(), |_, _, _| unreachable!()).is_err());
        }
        assert!(command(&["in.rgb", flag, "--id", id], |_| unreachable!(), |_, _, _| unreachable!()).is_err());
        for count in ["2", "3", "4"] {
            command(
                &["in.rgb", flag, count, "--id", id],
                |_| unreachable!(),
                |_, _, target| {
                    assert!(matches!(target, Target::KernelStack(_)));
                    assert_eq!(target.count(), 9 * count.parse::<usize>()?);
                    let source = Source { bytes: b"craft.rgb.2\nr = r".to_vec(), assignments: 1 };
                    assert!(matches!(source.bake(target, id, || false), Err(e) if e.contains("Cancelled")));
                    Ok(())
                },
            )
            .unwrap();
        }
        let p = b"craft.rgb.2\nrepeat 64 i\nr = r + 0\nend";
        assert_eq!(wire::request(Domain::Stack(Stages::Two), p, || false, |_| Ok(())), Err("Cancelled before starting."));
        assert!(matches!(wire::request(Domain::Stack(Stages::Three), p, || false, |_| Ok(())), Err(e) if e.contains("512")));
    }
}
