//! A fixed-size score for the four operations in the reviewed build.
use super::wire::{Frame, Result};
use craft_tile_preview::{FramePlan, Sampling};
use std::io::Read;

pub(super) const TAG: u8 = 5;
pub(super) const SIZE: [u32; 2] = [181, 157];
const SLOT: usize = 21;
const LENGTH: usize = SLOT * 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Sequence([u8; LENGTH]);

fn sampling(tag: u8) -> Result<Sampling> {
    match tag {
        1 => Ok(Sampling::Point),
        2 => Ok(Sampling::Stencil { radius: 1 }),
        3 => Ok(Sampling::Horizontal { radius: 3 }),
        4 => Ok(Sampling::Vertical { radius: 3 }),
        _ => Err("Unknown sequence operation."),
    }
}

fn encode(spec: &str, slot: &mut [u8]) -> Result<()> {
    if spec.len() > 128 {
        return Err("Pass exceeds 128 bytes.");
    }
    let mut fields = spec.split(':');
    slot[0] = match fields.next() {
        Some("iris") => 1,
        Some("relief") => 2,
        Some("rows") => 3,
        Some("columns") => 4,
        _ => return Err("Choose iris, relief, rows or columns."),
    };
    let mut number =
        || fields.next().and_then(|s| s.parse::<f32>().ok()).filter(|n| (0.0..=1.0).contains(n)).ok_or("Each pass needs finite unit values.");
    let phase = number()?;
    let controls = match slot[0] {
        3 => [number()?, 0.0, number()?, number()?],
        4 => [0.0, number()?, number()?, number()?],
        _ => [number()?, number()?, number()?, number()?],
    };
    if fields.next().is_some() {
        return Err("Unexpected pass controls.");
    }
    for (dst, value) in slot[1..].chunks_exact_mut(4).zip(std::iter::once(phase).chain(controls)) {
        dst.copy_from_slice(&value.to_le_bytes());
    }
    Ok(())
}

fn decode(slot: &[u8]) -> Result<(Frame, Sampling)> {
    let kind = sampling(slot[0])?;
    let mut values = [0.0; 5];
    for (dst, bytes) in values.iter_mut().zip(slot[1..].as_chunks::<4>().0) {
        *dst = f32::from_le_bytes(*bytes);
    }
    let [phase, a, b, c, d] = values;
    if (slot[0] == 3 && b.to_bits() != 0) || (slot[0] == 4 && a.to_bits() != 0) {
        return Err("Unexpected inactive axis control.");
    }
    let frame = Frame { size: SIZE, phase, controls: [a, b, c, d] };
    frame.len()?;
    Ok((frame, kind))
}

impl Sequence {
    pub(super) fn parse(args: &[String]) -> Result<Self> {
        if !(1..=2).contains(&args.len()) {
            return Err("Supply one or two passes after --allow-synthetic-sequence.");
        }
        let mut bytes = [0; LENGTH];
        for (spec, slot) in args.iter().zip(bytes.chunks_exact_mut(SLOT)) {
            encode(spec, slot)?;
        }
        Ok(Self(bytes))
    }

    pub(super) fn receive(mut input: impl Read) -> Result<Self> {
        let mut bytes = [0; LENGTH];
        input.read_exact(&mut bytes).map_err(|_| "Incomplete sequence.")?;
        let sequence = Self(bytes);
        // Refuse malformed controls or excess combined work before readiness.
        sequence.plan(sequence.frame()?)?;
        Ok(sequence)
    }

    pub(super) fn bytes(&self) -> &[u8] {
        &self.0
    }

    pub(super) fn frame(self) -> Result<Frame> {
        decode(&self.0[..SLOT]).map(|(frame, _)| frame)
    }

    pub(super) fn plan(self, stamp: Frame) -> Result<FramePlan> {
        let (first, second) = self.0.split_at(SLOT);
        let (frame, kind) = decode(first)?;
        if frame != stamp {
            return Err("Sequence disagrees with frame.");
        }
        let build = |f: Frame, kind| FramePlan::new(f.size, f.phase, f.controls, kind).map_err(|_| "Pass refused.");
        let plan = build(frame, kind)?;
        if second.iter().all(|&v| v == 0) {
            return Ok(plan);
        }
        let (frame, kind) = decode(second)?;
        plan.then(build(frame, kind)?).map_err(|_| "Sequence exceeds shared budget.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Recipe, isolated};
    use craft_tile_preview::{Pixel, Refusal};

    fn parse(specs: &[&str]) -> Result<Sequence> {
        Sequence::parse(&specs.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn refuse_ambiguous_or_invalid_requests_on_both_sides() {
        let one = "rows:1:1:1:1";
        assert!(parse(&[]).is_err());
        assert!(parse(&[one, one, one]).is_err());
        for invalid in [
            "guest.wasm",
            "craft_tile_run_v2:1:1:1:1:1",
            "iris:0:0:0:1",
            "rows:0:0:0:0:0",
            "columns:NaN:0:1:1",
            "relief:0:1:inf:1:1",
            "iris:0:0:0:1:1.1",
            "rows:0:0:0:-1",
        ] {
            assert!(parse(&[one, invalid]).is_err());
        }
        let single = parse(&[one]).unwrap();
        assert_eq!(Sequence::receive(single.bytes()), Ok(single));
        let mut padded = single.0;
        padded[LENGTH - 1] = 1;
        assert!(Sequence::receive(&padded[..]).is_err());
        let pair = parse(&[one, "relief:0:0:0:0:0"]).unwrap();
        for len in 0..LENGTH {
            assert!(Sequence::receive(&pair.bytes()[..len]).is_err());
        }
        for offset in [0, SLOT] {
            let mut unknown = pair.0;
            unknown[offset] = 255;
            assert!(Sequence::receive(&unknown[..]).is_err());
            for i in 0..5 {
                for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.1, 1.01] {
                    let mut bytes = pair.0;
                    let start = offset + 1 + i * 4;
                    bytes[start..start + 4].copy_from_slice(&bad.to_le_bytes());
                    assert!(Sequence::receive(&bytes[..]).is_err());
                }
            }
        }
        let mut stamp = pair.frame().unwrap();
        stamp.controls[3] = 0.0;
        assert!(pair.plan(stamp).is_err());
    }

    #[test]
    fn every_pair_shares_one_budget_and_requires_the_exact_echo() {
        let ops = ["iris:1:0.5:0.5:0.2:1", "relief:0:0.5:0.2:0.7:0.4", "rows:0:1:1:0.5", "columns:1:0.5:1:1"];
        let single = |op| {
            let s = parse(&[op]).unwrap();
            s.plan(s.frame().unwrap()).unwrap().fuel_limit()
        };
        for a in ops {
            for b in ops {
                let seq = parse(&[a, b]).unwrap();
                let guest = Recipe::Sequence(seq).review().unwrap();
                assert_eq!(guest.selection(), &[TAG]);
                assert_eq!(Sequence::receive(guest.payload()), Ok(seq));
                let fuel = guest.plan(seq.frame().unwrap()).unwrap().fuel_limit();
                assert_eq!(fuel, single(a) + single(b));
                assert!(fuel <= 83_720_000);
                let mut reply = guest.ready().to_vec();
                reply.extend(guest.payload());
                assert!(guest.accepts_ready(&reply[..]));
                assert!(!guest.accepts_ready(&reply[..reply.len() - 1]));
                for i in 0..reply.len() {
                    reply[i] ^= 1;
                    assert!(!guest.accepts_ready(&reply[..]));
                    reply[i] ^= 1;
                }
            }
        }
    }

    #[test]
    fn reversed_axes_with_independent_controls_match_whole_chart_after_cancellation() {
        use std::cell::Cell;
        let seq = parse(&["columns:1:0.5:1:1", "rows:0:1:1:0.5"]).unwrap();
        let recipe = Recipe::Sequence(seq);
        let frame = seq.frame().unwrap();
        assert!(isolated(recipe, frame, || false, || panic!("revoked")).is_err());
        let guest = recipe.review().unwrap();
        let kernel = guest.compile().unwrap();
        let plan = guest.plan(frame).unwrap();
        let [w, h] = SIZE.map(|n| n as usize);
        let input: Vec<Pixel> = (0..w * h)
            .map(|i| {
                let a = (i % 5) as f32 * 0.25;
                [a * (i % 13) as f32, a * (i % 7) as f32, a * (i % 11) as f32, a]
            })
            .collect();
        let mut expected = input.clone();
        for (dx, dy, mix, weights) in [(0, 2, 1.0, [1.0, 0.5, 0.0]), (3, 0, 0.5, [0.0, 0.5, 1.0])] {
            let prior = expected.clone();
            for (i, p) in expected.iter_mut().enumerate() {
                let (x, y) = (i % w, i / w);
                let before = prior[y.saturating_sub(dy) * w + x.saturating_sub(dx)];
                let after = prior[(y + dy).min(h - 1) * w + (x + dx).min(w - 1)];
                for (c, weight) in weights.into_iter().enumerate() {
                    let sample = before[c] * weight + after[c] * (1.0 - weight);
                    p[c] = (p[c] + mix * (sample - p[c]).max(0.0)).min(16.0 * p[3]);
                }
            }
        }
        let first = parse(&["columns:1:0.5:1:1"]).unwrap();
        let polls = Cell::new(0);
        first
            .plan(frame)
            .unwrap()
            .render(
                &kernel,
                || {
                    polls.set(polls.get() + 1);
                    true
                },
                || &input,
            )
            .unwrap();
        let cancelled = plan.render(
            &kernel,
            || {
                let remaining = polls.get();
                polls.set(remaining - 1);
                remaining > 1
            },
            || &input,
        );
        assert_eq!(cancelled, Err(Refusal::Stale));
        assert_ne!(expected, input);
        assert_eq!(plan.render(&kernel, || true, || &input).unwrap(), expected);
    }
}
