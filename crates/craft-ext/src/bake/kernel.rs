use super::{Draft, Result, wire};
use craft_plugin_review::{
    Settings,
    recipe::{
        Recipe,
        optics::{Optics, Pass},
    },
};

pub(super) fn weights(reply: &[u8]) -> Result<[f32; 9]> {
    let mut weights = [0.0; 9];
    if reply.len() != weights.len() * 12 {
        return Err("Expected nine kernel samples.");
    }
    for (weight, rgb) in weights.iter_mut().zip(reply.chunks_exact(12)) {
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

pub(super) fn draft(id: &str, weights: [f32; 9]) -> std::result::Result<Draft, String> {
    let grade = Settings::Grade { contrast: 1.0, saturation: 1.0, strength: 1.0 };
    let mut draft = Draft::from(Recipe::new(id, [1, 0, 0], grade)?);
    draft.optics = Some(Optics { version: 2, passes: vec![Pass::Kernel { weights, amount: 1.0, gain: 1.0, bias: 0.0 }] });
    draft.with_optical_panel()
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
            let draft = draft("studio.example.optical", taps).unwrap();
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
