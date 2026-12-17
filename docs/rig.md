# Two-bone IK for EffectCraft R03

Use five independent 2D layers. Put the upper arm's anchor at the shoulder and the forearm's anchor at the elbow. Place the tip pivot at the wrist in the rest pose. Animate a target to guide the wrist and a pole to choose where the elbow points. Bake one sample per frame to make editable native keys. Changing either control after baking requires a new solve.

[Example parameters](../examples/TwoBoneRig.json) are the strict `Rig` payload for `Command::Rig`. The host supplies all layer identities, controls and times. Call `Rig::validate` after deserializing. Version 1 accepts finite target offsets of up to one million pixels per axis and a pole deadband from zero to one million pixels. Unknown fields are rejected.

## Solve

The root stays fixed. Rest pivot distances give the two lengths. The tip follows the target plus its offset, clamped to the annulus between the absolute difference and the sum of the lengths. The elbow is one of the two circle intersections. A clamped sample reports `Pose::clamped` for preview.

In screen coordinates, `Clockwise` puts the elbow below a rightward aim and `Counterclockwise` puts it above. `Pole` chooses the side containing the pole. Inside the deadband it remembers the previous side, initially the rest side or clockwise for a straight arm. Keep the pole on one side to avoid a branch change. The deadband has a numerical floor of 1e-8 pixels.

Within 1e-8 pixels of the root, the solver retains the last aim, initially the rest tip direction. For a folded rest pose it chooses an axis perpendicular to the upper bone so an ambiguous pole preserves that pose. At equal lengths and zero reach, the elbow remains one upper length from the root. At unequal lengths and zero target distance, the tip stops at the inner radius along the retained aim. Rotations accumulate the shortest signed angle from each previous segment. Sample densely enough to distinguish turns under 180 degrees per step.

## EffectCraft builder contract

Import through `craft_plugin_review::field::rig` in the host.

1. Bind `Bindings { root, elbow, tip, target, pole }` using the five native `LayerId.0` values in one composition. Validate before sampling. The fixed graph only reads controls and immutable rest data. It rejects all repeated IDs. The host must reject parents and expressions on sampled transforms, including indirect dependencies. The planner has no access to native dependency graphs.
2. Require visible 2D layers with combined Position. Reject cameras, lights, auto-orientation, locked outputs, existing output keys and animated rest transforms. Keep anchors and scales static. Allow native Position keys on target and pole. Read `Rest { root, elbow, tip, rotation: [root_deg, elbow_deg] }` from composition pixel pivots and native Rotation. Use finite coordinates and angles within ±1,000,000 and lengths of at least 0.001 pixels.
3. Bound the chosen frame span before allocating or evaluating controls. Build 1–4096 strictly increasing `Sample { tick: Tick.0, target, pole }` values with native Position interpolation. Check cancellation during collection. Call `rig.bake(bindings, rest, &samples, stopped)` where `stopped: Fn() -> bool`. The result is `Result<Vec<Pose>, &'static str>`. Errors and cancellation discard the whole plan. A single sample solves a static pose. For a scrub preview solve the prefix from the same start so bend history matches Apply.
4. Show clamping and the four output tracks in review. On a private project copy, map each pose at `Tick(pose.tick)` as follows.

| Layer | Property | Absolute value |
| --- | --- | --- |
| Root | rotation | Param::Scalar(pose.rotation[0]) |
| Elbow | rotation | Param::Scalar(pose.rotation[1]) |
| Elbow | position | Param::Vec3 with pose.elbow XY and original Z |
| Tip | position | Param::Vec3 with pose.tip XY and original Z |

Follow the native motion writer in `crates/engine/src/cmd/plugin_review/motion.rs`. Set the property value to its first sample. Keep a constant track as a value. For changing tracks use linear `Keyframe::new`, disable spatial auto and insert with `set_key`. The cap is 16,384 keys. Rigidity holds at sample ticks. Independent linear tracks between samples can shorten a limb.

Bind review to the document revision, composition, chosen roles, rest transforms and sampled span. Keep the grant ticket with the immutable proposal. Discard it on any change or cancellation. Recheck the live stamp and finish the ticket immediately before committing the reviewed copy as one undoable edit. Leave controls and parenting untouched.
