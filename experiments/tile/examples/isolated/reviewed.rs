use super::sequence::{self, Sequence};
use super::wire::{Frame, Result};
use craft_tile_preview::{FramePlan, Kernel, Sampling};

const FIXTURE: &[u8] = include_bytes!("../../target/wasm32-unknown-unknown/release/craft_tile_example.wasm");
const REVIEWED: &[u8] = include_bytes!("../../target/reviewed-iris.wasm");

pub(super) fn verified(bytes: &[u8]) -> Result<()> {
    if bytes.is_empty() || bytes.len() > 256 * 1024 || bytes != REVIEWED {
        return Err("Embedded guest differs from the reviewed build.");
    }
    Ok(())
}

const READY: &[u8; 8] = b"IRISok02";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Recipe {
    Iris,
    Relief,
    Trail,
    IrisRelief,
    ReliefIris,
    Sequence(Sequence),
}

#[derive(Clone, Copy)]
pub(super) struct Reviewed(Recipe);

impl Recipe {
    pub(super) fn review(self) -> Result<Reviewed> {
        verified(FIXTURE)?;
        Ok(Reviewed(self))
    }

    pub(super) fn neighborhood(tag: u8) -> Result<Self> {
        match tag {
            1 => Ok(Self::Relief),
            2 => Ok(Self::Trail),
            3 => Ok(Self::IrisRelief),
            4 => Ok(Self::ReliefIris),
            _ => Err("Unknown neighborhood selection."),
        }
    }
}

impl Reviewed {
    pub(super) fn compile(self) -> Result<Kernel> {
        Kernel::compile(FIXTURE).map_err(|_| "Fixture refused.")
    }

    pub(super) fn plan(self, frame: Frame) -> Result<FramePlan> {
        let Frame { size, phase, controls } = frame;
        let stencil = Sampling::Stencil { radius: 1 };
        match self.0 {
            Recipe::Sequence(sequence) => return sequence.plan(frame),
            Recipe::Iris => FramePlan::new(size, phase, controls, Sampling::Point),
            Recipe::Relief => FramePlan::new(size, phase, controls, stencil),
            Recipe::Trail => FramePlan::new(size, phase, controls, Sampling::Separable { radius: 3 }),
            Recipe::IrisRelief | Recipe::ReliefIris => {
                let [opening, shade, contrast, depth] = controls;
                let iris = FramePlan::new(size, 1.0, [0.5, 0.5, opening, shade], Sampling::Point);
                let relief = FramePlan::new(size, phase, [0.0, contrast, depth, 0.65], stencil);
                let (first, second) = if self.0 == Recipe::IrisRelief { (iris, relief) } else { (relief, iris) };
                first.and_then(|plan| plan.then(second?))
            }
        }
        .map_err(|_| "Invalid parameters or frame exceeds the shared work budget.")
    }

    pub(super) fn arg(self) -> &'static str {
        match self.0 {
            Recipe::Iris => "--iris-worker",
            _ => "--relief-worker",
        }
    }

    pub(super) fn selection(self) -> &'static [u8] {
        match self.0 {
            Recipe::Sequence(_) => &[sequence::TAG],
            Recipe::Iris => &[],
            Recipe::Relief => &[1],
            Recipe::Trail => &[2],
            Recipe::IrisRelief => &[3],
            Recipe::ReliefIris => &[4],
        }
    }

    pub(super) fn payload(&self) -> &[u8] {
        match &self.0 {
            Recipe::Sequence(sequence) => sequence.bytes(),
            _ => &[],
        }
    }

    pub(super) fn accepts_ready(self, mut input: impl std::io::Read) -> bool {
        let mut header = [0; 8];
        let mut echo = vec![0; self.payload().len()];
        input.read_exact(&mut header).is_ok() && &header == self.ready() && input.read_exact(&mut echo).is_ok() && echo.as_slice() == self.payload()
    }

    pub(super) fn ready(self) -> &'static [u8; 8] {
        match self.0 {
            Recipe::Sequence(_) => b"SEQUok01",
            Recipe::Iris => READY,
            Recipe::Relief => b"EDGEok02",
            Recipe::Trail => b"PAIRok03",
            Recipe::IrisRelief => b"IRREok04",
            Recipe::ReliefIris => b"REIRok04",
        }
    }
}

#[cfg(test)]
pub(super) fn fixture() -> &'static [u8] {
    FIXTURE
}
