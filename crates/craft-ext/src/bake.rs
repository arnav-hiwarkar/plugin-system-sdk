//! Opt-in author computation over synthetic inputs only. No editor links this worker.
mod formula;
mod kernel;
#[path = "bake/program.rs"]
mod legacy;
mod limits;
mod process;
#[path = "bake/numeric.rs"]
mod program;
mod wire;

use craft_plugin_review::{Draft, SampledCurve, reference::Reference};
use legacy::{Op, REGISTERS};
use program::Program;
use std::{path::Path, time::Instant};
use wire::Domain;
pub use wire::Stages;

type Result<T> = std::result::Result<T, &'static str>;

/// Select one synthetic input domain for this bake.
#[derive(Clone, Copy, PartialEq)]
pub enum Target {
    Grid,
    Kernel,
    KernelStack(Stages),
    Curve(Reference),
}

impl Target {
    fn domain(self) -> Domain {
        match self {
            Self::Grid => Domain::Grid,
            Self::Kernel => Domain::Kernel,
            Self::KernelStack(n) => Domain::Stack(n),
            Self::Curve(_) => Domain::Curve,
        }
    }

    pub fn count(self) -> usize {
        self.domain().count()
    }
}

/// The bytes shown at review are the only bytes sent after authorization.
#[derive(Clone)]
pub struct Source {
    bytes: Vec<u8>,
    assignments: usize,
}

impl Source {
    pub fn read(path: &Path) -> std::result::Result<Self, String> {
        let bytes = crate::bounded(path, program::SOURCE_LIMIT).map_err(|e| e.to_string())?;
        let assignments = Program::parse(&bytes)?.assignments();
        Ok(Self { bytes, assignments })
    }

    pub fn assignments(&self) -> usize {
        self.assignments
    }

    pub fn text(&self) -> &str {
        std::str::from_utf8(&self.bytes).unwrap_or_default()
    }

    /// Call only after an explicit choice of synthetic inputs. An unsuccessful
    /// request returns no partial table or draft. No editor permissions travel.
    pub fn bake(&self, target: Target, id: &str, current: impl Fn() -> bool) -> std::result::Result<Draft, String> {
        let draft = match target {
            Target::Grid => Draft::from_cube(id, wire::bake(target.domain(), &self.bytes, &current)?.as_bytes())?,
            Target::Kernel | Target::KernelStack(_) => {
                let domain = target.domain();
                let taps = wire::request(domain, &self.bytes, &current, |reply| kernel::decode(domain, reply))?;
                kernel::draft(id, taps)?
            }
            Target::Curve(op) => SampledCurve::read(wire::bake(target.domain(), &self.bytes, &current)?.as_bytes())?.draft(id, op)?,
        };
        draft.recipe()?.pack()?;
        if current() { Ok(draft) } else { Err("Cancelled before accepting the draft.".into()) }
    }
}

/// Handle only the internal pipe protocol, before any UI or file access.
pub fn worker_entry() -> Option<bool> {
    let mut args = std::env::args_os().skip(1);
    let domain = match args.next()?.to_str()? {
        "--rgb-worker" => Domain::Grid,
        "--kernel-worker" => Domain::Kernel,
        "--kernel2-worker" => Domain::Stack(Stages::Two),
        "--kernel3-worker" => Domain::Stack(Stages::Three),
        "--kernel4-worker" => Domain::Stack(Stages::Four),
        "--curve-worker" => Domain::Curve,
        _ => return None,
    };
    if args.next().is_some() {
        return Some(false);
    }
    Some(
        wire::worker(domain, Ok, |program, _, _, inputs, until| {
            inputs
                .iter()
                .map(|&pixel| {
                    if Instant::now() >= until {
                        return Err("Worker expired.");
                    }
                    program.evaluate(pixel)
                })
                .collect()
        })
        .is_ok(),
    )
}

fn evaluate_legacy(program: &legacy::Program, pixel: [f32; 4]) -> Result<[f32; 4]> {
    let mut r = [0.0; REGISTERS];
    r[..3].copy_from_slice(&pixel[..3]);
    for _ in 0..program.steps {
        for instruction in &program.ops {
            let (destination, value) = match *instruction {
                Op::Set(i, v) => (i, v),
                Op::Unary(i, op, a) => (
                    i,
                    match op {
                        "abs" => r[a].abs(),
                        "neg" => -r[a],
                        "floor" => r[a].floor(),
                        "ceil" => r[a].ceil(),
                        "sqrt" => r[a].sqrt(),
                        "nearest" => r[a].round_ties_even(),
                        _ => return Err("Unsupported unary operation."),
                    },
                ),
                Op::Binary(i, op, a, b) => (
                    i,
                    match op {
                        "add" => r[a] + r[b],
                        "sub" => r[a] - r[b],
                        "mul" => r[a] * r[b],
                        "div" => r[a] / r[b],
                        "min" => r[a].min(r[b]),
                        "max" => r[a].max(r[b]),
                        _ => return Err("Unsupported binary operation."),
                    },
                ),
                Op::Pick(i, a, b, c, d) => (i, if r[a] < r[b] { r[c] } else { r[d] }),
            };
            if !value.is_finite() {
                return Err("Non-finite intermediate.");
            }
            r[destination] = value;
        }
    }
    Ok([r[0], r[1], r[2], pixel[3]])
}

pub fn command(
    args: &[&str],
    operation: impl FnOnce(&str) -> crate::Result<Reference>,
    run: impl FnOnce(&str, &str, Target) -> crate::Result<()>,
) -> crate::Result<()> {
    match args {
        [file, "--allow-generated-grid", "--id", id] => run(file, id, Target::Grid),
        [file, "--allow-generated-curve", op, "--id", id] => run(file, id, Target::Curve(operation(op)?)),
        [file, "--allow-generated-kernel", "--id", id] => run(file, id, Target::Kernel),
        [file, "--allow-generated-kernel-stack", count, "--id", id] => {
            let stages = match *count {
                "2" => Stages::Two,
                "3" => Stages::Three,
                "4" => Stages::Four,
                _ => return Err("Choose 2, 3 or 4 kernel stages.".into()),
            };
            run(file, id, Target::KernelStack(stages))
        }
        _ => Err("Use bake <source.rgb> <--allow-generated-grid|--allow-generated-curve operation|--allow-generated-kernel|--allow-generated-kernel-stack 2..4> --id <owned-id>.".into()),
    }
}

#[cfg(test)]
mod tests;
