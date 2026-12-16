use craft_plugin_review::{
    Review, SDK_PIN,
    glow::{Package, ReceiptComparison, SCHEMA_ID},
};

fn fixture(id: &str) -> (Vec<u8>, String) {
    let p = Package::encode(id, [0, 1, 0], SDK_PIN, &["exact", "EC255", "PC255"]).unwrap();
    (p.bytes().to_vec(), format!("{} {SCHEMA_ID}\n", p.digest()))
}

#[test]
fn retained_bytes_are_session_local_and_reimport_always_starts_off() {
    let (mut bytes, line) = fixture("org.example.glow");
    let mut first = Review::default();
    let mut second = Review::default();
    assert!(first.compare(&line).is_err());
    let initial = first.import(&bytes).unwrap();
    assert!(!initial.enabled);
    assert_eq!(initial.comparison, None);
    second.import(&bytes).unwrap();
    let original = bytes.clone();
    bytes.fill(0);
    let status = first.compare(&line).unwrap();
    assert_eq!(status.comparison, Some(ReceiptComparison::Match));
    assert!(!status.enabled);
    assert_eq!(second.status(), Some(initial.clone()));
    assert_eq!(first.import(&original).unwrap(), initial);
    assert!(first.import(&bytes).is_err());
    assert!(first.status().is_none());
    assert!(first.compare(&line).is_err());
}

#[test]
fn changing_the_line_or_package_retires_the_previous_match() {
    let (bytes, line) = fixture("org.example.glow");
    let (replacement, _) = fixture("org.example.other");
    let mut session = Review::default();
    session.import(&bytes).unwrap();
    assert_eq!(session.compare(&line).unwrap().comparison, Some(ReceiptComparison::Match));
    assert_eq!(session.compare("").unwrap().comparison, Some(ReceiptComparison::Invalid));
    assert!(!session.status().unwrap().enabled);
    session.import(&replacement).unwrap();
    let status = session.compare(&line).unwrap();
    assert_eq!(status.comparison, Some(ReceiptComparison::Mismatch));
    assert!(!status.enabled);
    session.clear();
    assert!(session.status().is_none());
}

#[test]
fn recipe_pairs_negotiate_their_own_adapter_and_old_consent_never_returns() {
    use craft_plugin_review::{recipe::Recipe, reference::Reference};
    macro_rules! pair {
        ($name:literal, $entry:ident) => {
            (
                include_bytes!(concat!("../../../../examples/recipes/", $name, ".json")).as_slice(),
                include_bytes!(concat!("../../../../examples/recipes/", $name, ".craftplugin")).as_slice(),
                Reference::$entry,
            )
        };
    }
    for (source, bytes, entry) in [pair!("Arctic", Beacon), pair!("Roundtable", Dialogue), pair!("Texture", Portrait)] {
        let recipe = Recipe::parse(source).unwrap();
        assert_eq!(recipe.pack().unwrap(), bytes);
        let mut review = Review::default();
        assert!(!review.import(bytes).unwrap().enabled);
        for host in [Reference::Beacon, Reference::Dialogue, Reference::Portrait] {
            assert_eq!(review.offer(host).is_ok(), entry == host);
        }
        let offer = review.offer(entry).unwrap();
        assert_ne!(offer.settings, entry.defaults());
        let grant = review.enable(&offer, 7).unwrap();
        assert_eq!(grant.check(&review, &7).unwrap(), recipe.settings);
        assert!(grant.check(&review, &8).is_err());
        assert!(grant.finish(&review, &7).is_err());
        let old = review.enable(&offer, 7).unwrap();
        review.import(bytes).unwrap();
        assert!(review.enable(&offer, 7).is_err());
        assert!(old.finish(&review, &7).is_err());
        let fresh = review.offer(entry).unwrap();
        review.enable(&fresh, 7).unwrap().finish(&review, &7).unwrap();
    }
}

#[test]
fn a_field_and_pressure_pack_require_both_capabilities_and_cancellation_retires_the_job() {
    use craft_plugin_review::{Capabilities, recipe::Recipe, reference::Reference::Portrait};
    let source = include_bytes!("../../../../examples/recipes/Moon.json");
    let bytes = include_bytes!("../../../../examples/recipes/Moon.craftplugin");
    assert_eq!(Recipe::parse(source).unwrap().pack().unwrap().as_slice(), bytes);
    let mut review = Review::default();
    review.import(bytes).unwrap();
    for missing in [
        Capabilities { field_v1: false, ..Capabilities::ALL },
        Capabilities { pressure: false, ..Capabilities::ALL },
        Capabilities { mask_paint: false, ..Capabilities::ALL },
    ] {
        assert!(review.offer_with(Portrait, missing).is_err());
    }
    let offer = review.offer_with(Portrait, Capabilities::ALL).unwrap();
    let grant = review.enable(&offer, ()).unwrap();
    let resources = grant.portrait(&review, &()).unwrap();
    let mut field = resources.field.unwrap().prepare(129, 129).unwrap();
    let mut row = [[0.0; 3]; 129];
    field.row(64, &mut row).unwrap();
    assert_eq!(row[0], row[128]);
    assert_ne!(row[64], row[0]);
    assert!(resources.brushes.unwrap().brush("wash").is_ok());
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let worker = grant.cancellation();
    let a = Arc::new(AtomicBool::new(false));
    let b = Arc::new(AtomicBool::new(false));
    let job = worker.for_request(a.clone()).unwrap();
    let other = worker.for_request(b.clone()).unwrap();
    job.cancel();
    assert!(a.load(Ordering::Acquire));
    assert!(!worker.is_cancelled());
    assert!(!other.is_cancelled());
    review.clear();
    assert!(b.load(Ordering::Acquire));
    assert!(other.is_cancelled());
    assert!(worker.is_cancelled());
    assert!(grant.finish(&review, &()).is_err());
}

#[test]
fn animated_and_audio_fields_need_an_explicit_signal_adapter() {
    use craft_plugin_review::{
        Capabilities,
        recipe::{Node, Recipe},
    };
    for (source, package) in [
        (
            include_bytes!("../../../../examples/recipes/Orbit.json").as_slice(),
            include_bytes!("../../../../examples/recipes/Orbit.craftplugin").as_slice(),
        ),
        (
            include_bytes!("../../../../examples/recipes/Interview.json").as_slice(),
            include_bytes!("../../../../examples/recipes/Interview.craftplugin").as_slice(),
        ),
    ] {
        let mut recipe = Recipe::parse(source).unwrap();
        assert_eq!(recipe.pack().unwrap(), package);
        let op = recipe.settings.operation();
        let mut review = Review::default();
        review.import(package).unwrap();
        assert!(review.offer(op).is_err());
        let offer = review.offer_with(op, Capabilities { field_v1: true, ..Default::default() }).unwrap();
        let grant = review.enable(&offer, ()).unwrap();
        assert_eq!(grant.field(&review, &()).unwrap(), recipe.field.as_ref());
        recipe.api = [1, 1];
        assert!(recipe.pack().is_err());
        recipe.api = [1, 2];
        recipe.field.as_mut().unwrap().nodes.push(Node::Position);
        assert!(recipe.pack().is_err());
    }
}

#[cfg(feature = "author")]
#[test]
fn palette_training_is_local_and_its_portable_program_rechecks_admission() {
    use craft_plugin_review::{Adapter, Swatches, reference::Reference};
    let samples = Swatches::read(include_bytes!("../../../../examples/learning/Marigold.json")).unwrap();
    assert!(samples.fit(|| false).is_err());
    let model = samples.fit(|| true).unwrap();
    assert!(model.margin([255, 160, 40]) > 0.0);
    assert!(model.margin([30, 60, 20]) < 0.0);
    let draft = model.draft("studio.example.training", Reference::Grade).unwrap();
    let recipe = draft.recipe().unwrap();
    assert!(recipe.field.as_ref().unwrap().nodes.len() > 32);
    let mut review = Review::default();
    assert!(!review.import(&recipe.pack().unwrap()).unwrap().enabled);
    assert!(review.offer_for(Adapter::PhotoSelectionV5).is_err());
    assert!(review.offer_for(Adapter::PhotoSelectionV6).is_ok());
}

#[cfg(feature = "author")]
#[test]
fn inserting_a_second_pair_keeps_the_point_and_the_compact_program() {
    use craft_plugin_review::{Combine, Control, Template};
    let a = Template::named("Portal").unwrap().create("studio.example.pair").unwrap();
    let points = |d: &craft_plugin_review::Draft| Control::points(&d.recipe().unwrap().controls().unwrap()).len();
    assert!(points(&a) > 0);
    let b = a.combine(&a, Combine::Blend).unwrap();
    assert_eq!(points(&b), 2 * points(&a));
    assert_eq!(points(&b.compact().unwrap()), points(&b));
}

#[cfg(feature = "author")]
#[test]
fn dialogue_volume_needs_the_new_picker_and_starts_off() {
    use craft_plugin_review::{Adapter, Draft};
    let draft = Draft::read(include_bytes!("../../../../examples/recipes/Underscore.json")).unwrap();
    let package = draft.recipe().unwrap().pack().unwrap();
    assert_eq!(package.as_slice(), include_bytes!("../../../../examples/recipes/Underscore.craftplugin"));
    let mut review = Review::default();
    assert!(!review.import(&package).unwrap().enabled);
    assert!(review.offer_for(Adapter::FilmDialogueV5).is_err());
    assert!(review.offer_for(Adapter::FilmDialogueV6).unwrap().required.outputs);
    assert!(!review.status().unwrap().enabled);
    assert!(draft.with_ducking().is_err());
    let chair = Draft::read(include_bytes!("../../../../examples/recipes/Chair.json")).unwrap();
    let music = chair.with_ducking().unwrap();
    assert_eq!(music.blocks().unwrap().len(), chair.blocks().unwrap().len() + 9);
    assert!(music.recipe().unwrap().field.unwrap().has_outputs());
}

#[cfg(feature = "author")]
#[test]
fn every_template_rebuilds_its_off_package_and_negotiates_a_picker() {
    use craft_plugin_review::{Capabilities, Draft, Template};
    let recipes = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/recipes");
    let mut names = std::collections::BTreeSet::new();
    for template in Template::ALL {
        assert!(names.insert(template.name.to_ascii_lowercase()), "Repeated template {}", template.name);
        let stem = recipes.join(template.name);
        let source = std::fs::read(stem.with_extension("json")).unwrap();
        let bytes = std::fs::read(stem.with_extension("craftplugin")).unwrap();
        let draft = Draft::read(&source).unwrap_or_else(|e| panic!("{}: {e}", template.name));
        assert!(draft.recipe().unwrap().pack().unwrap() == bytes, "{}", template.name);
        let mut review = Review::default();
        assert!(!review.import(&bytes).unwrap().enabled);
        let offer = review.offer_with(template.operation, Capabilities::ALL).unwrap();
        let destinations = offer.destinations();
        assert!(destinations.iter().any(|d| d.compatible.is_ok()), "{} {destinations:?}", template.name);
        for destination in destinations {
            assert_eq!(review.offer_for(destination.adapter).is_ok(), destination.compatible.is_ok(), "{} {:?}", template.name, destination.adapter);
        }
        assert!(!review.status().unwrap().enabled);
    }
}

#[cfg(feature = "author")]
#[test]
fn sampled_curves_stay_editable_for_every_operation() {
    use craft_plugin_review::{SampledCurve, reference::Reference};
    let ramp = SampledCurve::new(vec![[0.0; 3], [0.5, 0.0, 1.0], [1.0; 3]]).unwrap();
    for count in [2, 5, SampledCurve::MAX_POINTS] {
        let curve = ramp.resampled(count).unwrap();
        for &operation in Reference::ALL {
            let draft = curve.draft("org.example.samples", operation).unwrap_or_else(|e| panic!("{operation:?} {count}: {e}"));
            let bytes = draft.recipe().unwrap().pack().unwrap();
            let mut review = Review::default();
            assert!(!review.import(&bytes).unwrap().enabled);
            assert_eq!(SampledCurve::from_blocks(operation, &draft.blocks().unwrap()), Some((curve.clone(), 0.0, 1.0)), "{operation:?} {count}");
        }
    }
}

#[cfg(feature = "author")]
#[test]
fn new_optical_passes_require_an_opted_in_editor_and_api() {
    use craft_plugin_review::{Adapter, Template};
    for name in ["Telecast", "Radiance", "Monitor", "Twilight"] {
        let mut recipe = Template::named(name).unwrap().create("org.example.optical").unwrap().recipe().unwrap();
        let mut review = Review::default();
        assert!(!review.import(&recipe.pack().unwrap()).unwrap().enabled);
        for old in [Adapter::EffectLayerV9, Adapter::FilmClipV9, Adapter::PhotoSelectionV9] {
            assert!(review.offer_for(old).err().unwrap().contains("v10"));
        }
        for host in [Adapter::EffectLayerV10, Adapter::FilmClipV10, Adapter::PhotoSelectionV10] {
            assert!(review.offer_for(host).unwrap().required.optics_v3);
        }
        recipe.api = [1, 29];
        assert!(recipe.pack().is_err());
        recipe.optics.as_mut().unwrap().version = 2;
        assert!(recipe.pack().is_err());
    }
}

#[cfg(feature = "author")]
#[test]
fn layer_contacts_use_only_granted_pivots_and_require_the_planar_adapter() {
    use craft_plugin_review::{Adapter, Settings, Template, recipe::LayerPlane};
    for name in ["Ricochet", "PlumbLine"] {
        let mut recipe = Template::named(name).unwrap().create("org.example.discs").unwrap().recipe().unwrap();
        let mut review = Review::default();
        assert!(!review.import(&recipe.pack().unwrap()).unwrap().enabled);
        assert!(review.offer_for(Adapter::EffectLayerV10).err().unwrap().contains("v11"));
        assert!(review.offer_for(Adapter::PhotoSelectionV10).is_err());
        let offer = review.offer_for(Adapter::EffectLayerV11).unwrap();
        assert!(offer.required.layer_contacts);
        let Settings::Motion(m) = recipe.settings else { panic!("expected Motion") };
        let sim = recipe.simulation.unwrap();
        let plane = LayerPlane { size: [1000., 500.], positions: &[[460., 150.], [540., 150.], [540., 150.]] };
        let bake = |plane| m.simulated_tracks(&sim, plane, None, || false);
        let a = bake(plane).unwrap();
        assert_eq!(a, bake(plane).unwrap());
        assert_eq!(a.len(), 3);
        assert_eq!(a[1].len(), 33);
        assert_ne!(a[1], a[2]);
        assert!(
            a.iter().all(|t| t[0] == [0., 0., 1.] && t.iter().all(|v| v[2] == 1.0 && v[1] <= 0.2 + sim.floor - sim.layer_radius.unwrap() + 1e-5))
        );
        assert_eq!(a[0].iter().all(|v| *v == [0., 0., 1.]), sim.pin_first);
        let calls = std::cell::Cell::new(0);
        assert!(
            m.simulated_tracks(&sim, plane, None, || {
                calls.set(calls.get() + 1);
                calls.get() > 40
            })
            .unwrap_err()
            .contains("cancelled")
        );
        assert!(bake(LayerPlane { positions: &[[0., 500.]], ..plane }).is_err());
        assert!(bake(LayerPlane { positions: &[[f32::NAN, 0.]], ..plane }).is_err());
        assert!(bake(LayerPlane { positions: &[[0., 0.]; 13], ..plane }).is_err());
        assert!(bake(LayerPlane { positions: &[[100., 100.]], ..plane }).is_err() == sim.pin_first);
        recipe.api = [1, 30];
        assert!(recipe.pack().is_err());
        recipe.api = [1, 31];
        recipe.simulation.as_mut().unwrap().velocity[2] = 1.0;
        assert!(recipe.pack().is_err());
    }
}

#[cfg(feature = "author")]
#[test]
fn exponential_diffusion_needs_v12_and_optics_four() {
    use craft_plugin_review::{Adapter::*, Template};
    for name in ["Aureole", "Firelight"] {
        let mut recipe = Template::named(name).unwrap().create("org.example.diffusion").unwrap().recipe().unwrap();
        let mut review = Review::default();
        assert!(!review.import(&recipe.pack().unwrap()).unwrap().enabled);
        for host in [EffectLayerV11, FilmClipV10, PhotoSelectionV10] {
            assert!(review.offer_for(host).err().unwrap().contains("v12"));
        }
        for host in [EffectLayerV12, FilmClipV12, PhotoSelectionV12] {
            assert!(review.offer_for(host).unwrap().required.optics_v4);
        }
        recipe.api = [1, 31];
        assert!(recipe.pack().is_err());
        recipe.api = [1, 32];
        recipe.optics.as_mut().unwrap().version = 3;
        assert!(recipe.pack().is_err());
    }
}

#[cfg(feature = "author")]
#[test]
fn timing_packages_cannot_switch_actions_or_scope_after_review() {
    use craft_plugin_review::{
        Adapter::*,
        Settings, Template,
        recipe::{Timing, TimingMode, TimingStep},
    };
    let mut review = Review::default();
    for name in ["RippleTime", "Upbeat", "Relay", "Headroom", "Countdown", "GlideKeys", "KeyWave", "EchoEase", "EchoValue"] {
        let mut r = Template::named(name).unwrap().create("org.example.timing").unwrap().recipe().unwrap();
        let Settings::Timing(t) = r.settings else { panic!("expected timing") };
        assert!(!review.import(&r.pack().unwrap()).unwrap().enabled);
        for old in [EffectLayerV12, FilmClipV12, FilmDialogueV9, PhotoSelectionV12] {
            assert!(review.offer_for(old).is_err());
        }
        let offer = review.offer_for(EffectLayerV13).unwrap();
        assert!(offer.required.timing);
        assert_eq!(offer.permission, t.mode.permission());
        let grant = review.enable(&offer, 7).unwrap();
        assert!(
            grant
                .program(
                    &review,
                    &7,
                    &[],
                    Settings::Timing(Timing {
                        mode: if t.mode == TimingMode::Ease { TimingMode::CopyValue } else { TimingMode::Ease },
                        frames: 0,
                        reverse: false
                    })
                )
                .is_err()
        );
        assert!(t.steps(None, 0).is_err());
        assert!(t.steps(None, if t.mode.keys() { 129 } else { 33 }).is_err());
        let steps = t.steps(r.field.as_ref(), 3).unwrap();
        match name {
            "RippleTime" => assert_eq!(steps, vec![TimingStep::Frames(0), TimingStep::Frames(9), TimingStep::Frames(18)]),
            "Upbeat" => assert_eq!(steps, vec![TimingStep::Frames(-6); 3]),
            "Countdown" => assert_eq!(steps[0], TimingStep::Frames(15)),
            "GlideKeys" => assert_eq!(steps[0], TimingStep::Ease { incoming: 0.5, outgoing: 0.3 }),
            "EchoEase" | "EchoValue" => assert!(t.steps(None, 1).is_err()),
            _ => {}
        }
        r.api = [1, 32];
        assert!(r.pack().is_err());
    }
}

#[cfg(feature = "author")]
#[test]
fn lens_and_grain_need_v14_without_timing_on_clip_or_selection() {
    use craft_plugin_review::{Adapter::*, Template};
    for name in ["Glasshouse", "SilverDust", "Darkroom", "Porthole"] {
        let mut recipe = Template::named(name).unwrap().create("org.example.glass").unwrap().recipe().unwrap();
        let mut review = Review::default();
        assert!(!review.import(&recipe.pack().unwrap()).unwrap().enabled);
        for host in [EffectLayerV13, FilmClipV12, PhotoSelectionV12] {
            assert!(review.offer_for(host).err().unwrap().contains("v14"));
        }
        for host in [EffectLayerV14, FilmClipV14, PhotoSelectionV14] {
            assert!(review.offer_for(host).unwrap().required.optics_v5);
            assert_eq!(host.capabilities().timing, matches!(host, EffectLayerV14));
        }
        assert!(review.offer_for(FilmDialogueV9).is_err());
        recipe.api = [1, 33];
        assert!(recipe.pack().is_err());
        recipe.api = [1, 34];
        recipe.optics.as_mut().unwrap().version = 4;
        assert!(recipe.pack().is_err());
    }
}

#[cfg(feature = "author")]
#[test]
fn optical_panels_round_trip_the_catalog_and_isolate_the_selected_pass() {
    use craft_plugin_review::{Adapter, Draft, Settings, Template};
    let passes = |draft: &Draft| {
        let r = draft.recipe().unwrap();
        let Settings::Grade { contrast, saturation, strength } = r.settings else { panic!() };
        r.optics.unwrap().bind(r.field.as_ref(), contrast, saturation, strength).unwrap().passes().to_vec()
    };
    let mut total = 0;
    for item in Template::search("", None) {
        let draft = item.template.create("org.example.optics").unwrap();
        if draft.optics.is_none() {
            continue;
        }
        let before = passes(&draft);
        let panel = draft.with_optical_panel().unwrap_or_else(|e| panic!("{}: {e}", item.template.name));
        assert_eq!(before, passes(&panel));
        assert_eq!(panel.variations.len(), draft.variations.len());
        let recipe = panel.recipe().unwrap();
        let controls = recipe.controls().unwrap();
        assert_eq!(controls.len(), before.len() * 3);
        let mut review = Review::default();
        assert!(!review.import(&recipe.pack().unwrap()).unwrap().enabled);
        for host in [Adapter::EffectLayerV15, Adapter::FilmClipV15, Adapter::PhotoSelectionV15] {
            if recipe.optics.as_ref().unwrap().version > 6 {
                assert!(review.offer_for(host).is_err());
            } else {
                review.offer_for(host).unwrap();
            }
        }
        for host in [Adapter::EffectLayerV17, Adapter::FilmClipV17, Adapter::PhotoSelectionV17] {
            review.offer_for(host).unwrap();
        }
        assert!(review.offer_for(Adapter::FilmDialogueV9).is_err());
        for (i, control) in controls.iter().enumerate() {
            let mut changed = panel.clone();
            let value = if control.default == control.max { control.min } else { control.max };
            changed.set_default(i, value).unwrap();
            for (j, (a, b)) in before.iter().zip(passes(&changed)).enumerate() {
                assert_eq!(a != &b, i / 3 == j, "{} {} pass {j}", item.template.name, control.label);
            }
        }
        total += 1;
    }
    assert!(total >= 12);
    let mut original = Template::named("Glasshouse").unwrap().create("org.example.crt").unwrap();
    let mut other = original.clone();
    other.set_default(0, 0.75).unwrap();
    original = original.with_variation("Strong", &other).unwrap();
    let generated = original.with_optical_panel().unwrap();
    assert_eq!(passes(&other), passes(&generated.use_variation("Strong").unwrap()));
    assert!(Template::named("Harbor").unwrap().create("org.example.look").unwrap().with_optical_panel().is_err());
}

#[cfg(feature = "author")]
#[test]
fn optical_assembly_binds_each_input_before_renumbering() {
    use craft_plugin_review::{Draft, Settings, Template};
    let load = |name: &str| Template::named(name).unwrap().create("org.example.stack").unwrap();
    let bound = |d: &Draft| {
        let r = d.recipe().unwrap();
        r.optics.unwrap().bind(r.field.as_ref(), 1., 1., 1.).unwrap().passes().to_vec()
    };
    let a = load("Aureole").with_optical_panel().unwrap();
    let b = load("Porthole").with_optical_panel().unwrap();
    let mut bright = a.clone();
    bright.set_default(0, 3.25).unwrap();
    let mut curved = b.clone();
    curved.set_default(0, 0.75).unwrap();
    let left = a.with_variation("Bright", &bright).unwrap().with_variation("Pair", &bright).unwrap();
    let right = b.with_variation("Curved", &curved).unwrap().with_variation("pair", &curved).unwrap();
    let binary = right.recipe().unwrap().pack().unwrap();
    for data in [binary, right.source().unwrap()] {
        let combined = left.append_optics(&Draft::donor(&data).unwrap()).unwrap();
        assert_eq!(combined.variations.len(), 3);
        assert_eq!(bound(&combined), [bound(&a), bound(&b)].concat());
        for (label, x, y) in [("Bright", &bright, &b), ("Curved", &a, &curved), ("Pair", &bright, &curved)] {
            assert_eq!(bound(&combined.use_variation(label).unwrap()), [bound(x), bound(y)].concat());
        }
        let twice = combined.append_optics(&combined).unwrap();
        assert_eq!(bound(&twice).len(), 4);
        assert!(twice.append_optics(&b).is_err());
    }
    let mut tinted = b;
    if let Settings::Grade { contrast, .. } = &mut tinted.settings {
        *contrast = 1.1;
    }
    assert!(a.append_optics(&tinted).is_err());
    assert!(a.append_optics(&load("Harbor")).is_err());
    assert!(Draft::donor(b"PK").is_err());
}

#[cfg(feature = "author")]
#[test]
fn contour_controls_require_v15_and_a_finite_palette() {
    use craft_plugin_review::{Adapter::*, Template, recipe::optics::Pass};
    for name in ["TraceLight", "Cutline", "NeonWeave"] {
        let mut r = Template::named(name).unwrap().create("org.example.edge").unwrap().recipe().unwrap();
        let mut review = Review::default();
        assert!(!review.import(&r.pack().unwrap()).unwrap().enabled);
        for host in [EffectLayerV14, FilmClipV14, PhotoSelectionV14] {
            assert!(review.offer_for(host).err().unwrap().contains("v15"));
        }
        for host in [EffectLayerV15, FilmClipV15, PhotoSelectionV15] {
            assert!(review.offer_for(host).unwrap().required.optics_v6);
        }
        r.api = [1, 34];
        assert!(r.pack().is_err());
        r.api = [1, 35];
        r.optics.as_mut().unwrap().version = 5;
        assert!(r.pack().is_err());
        let plan = r.optics.as_mut().unwrap();
        plan.version = 6;
        for pass in &mut plan.passes {
            if let Pass::Contour { colors, .. } = pass {
                colors[2][1] = f32::NAN;
            }
        }
        assert!(r.pack().is_err());
    }
}

#[cfg(feature = "author")]
#[test]
fn panel_packages_negotiate_before_consent_and_search_across_tabs() {
    use craft_plugin_review::{Adapter::*, ControlView, Draft, panel::Navigation};
    for (source, packed) in [
        (
            include_bytes!("../../../../examples/recipes/Chromapath.json").as_slice(),
            include_bytes!("../../../../examples/recipes/Chromapath.craftplugin").as_slice(),
        ),
        (
            include_bytes!("../../../../examples/recipes/ColorDeck.json").as_slice(),
            include_bytes!("../../../../examples/recipes/ColorDeck.craftplugin").as_slice(),
        ),
    ] {
        let mut recipe = Draft::read(source).unwrap().recipe().unwrap();
        assert_eq!(recipe.pack().unwrap(), packed);
        let mut review = Review::default();
        assert!(!review.import(packed).unwrap().enabled);
        for old in [EffectLayerV15, FilmClipV15, PhotoSelectionV15, FilmDialogueV9] {
            assert!(review.offer_for(old).is_err());
        }
        for current in [EffectLayerV16, FilmClipV16, PhotoSelectionV16] {
            let offer = review.offer_for(current).unwrap();
            assert!(offer.required.workspace);
            let values = offer.defaults();
            let mut nav = Navigation { page: "Unknown".into(), query: String::new() };
            assert!(nav.pages(&offer.controls, &values).len() >= 2);
            assert!(!nav.rows(&offer.controls, &values).is_empty());
            if offer.required.long_program {
                assert_eq!(offer.controls.len(), 25);
            } else {
                nav.query = "  eXPosURE ".into();
                let rows = nav.rows(&offer.controls, &values);
                assert_eq!(rows.len(), 1);
                assert_eq!(offer.controls[rows[0]].style.view, ControlView::Dial);
            }
        }
        recipe.api = [1, 35];
        assert!(recipe.pack().is_err());
    }
}

#[cfg(feature = "author")]
#[test]
fn aperture_requires_reviewed_v17_destinations_and_valid_geometry() {
    use craft_plugin_review::{Adapter::*, Template, recipe::optics::Pass};
    for name in ["LanternLight", "NightGlass", "PrismStop"] {
        let mut recipe = Template::named(name).unwrap().create("org.example.aperture").unwrap().recipe().unwrap();
        let mut review = Review::default();
        assert!(!review.import(&recipe.pack().unwrap()).unwrap().enabled);
        for host in [EffectLayerV16, FilmClipV16, PhotoSelectionV16] {
            assert!(review.offer_for(host).err().unwrap().contains("v17"));
        }
        for host in [EffectLayerV17, FilmClipV17, PhotoSelectionV17] {
            assert!(review.offer_for(host).unwrap().required.optics_v7);
        }
        recipe.api = [1, 36];
        assert!(recipe.pack().is_err());
        recipe.api = [1, 37];
        let plan = recipe.optics.as_mut().unwrap();
        plan.version = 6;
        assert!(plan.validate().is_err());
        plan.version = 7;
        if let Pass::Aperture { blades, .. } = &mut plan.passes[0] {
            *blades = 2;
        }
        assert!(recipe.pack().is_err());
    }
}
