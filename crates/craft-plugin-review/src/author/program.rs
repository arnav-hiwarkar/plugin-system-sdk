use super::{
    Draft, Recipe, Settings,
    blocks::{Block, Op},
};
use crate::ControlKind;
use std::{marker::PhantomData, ops::RangeInclusive};

type Scope<'id> = PhantomData<fn(&'id ()) -> &'id ()>;

/// The three components produced by one earlier instruction. A wire belongs to exactly one build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wire<'id>(u8, Scope<'id>);

/// A bounded author-side calculation. Build one with Draft::build_program.
pub struct Program<'id> {
    blocks: Vec<Block>,
    scope: Scope<'id>,
}

impl Draft {
    /// Construct an editable named program without numeric node indices. Only the returned branch is exported.
    /// The callback runs in the author's local tool and is never serialized or invoked in an editor.
    pub fn build_program(
        id: &str,
        version: [u32; 3],
        settings: Settings,
        build: impl for<'id> FnOnce(&mut Program<'id>) -> Result<Wire<'id>, String>,
    ) -> Result<Self, String> {
        let draft = Draft::from(Recipe::new(id, version, settings)?);
        draft.with_blocks(&Program::build(build)?)
    }
}

impl Program<'_> {
    /// Lower a computation to editable instructions without creating a recipe.
    pub fn build(build: impl for<'a> FnOnce(&mut Program<'a>) -> Result<Wire<'a>, String>) -> Result<Vec<Block>, String> {
        let mut p = Program { blocks: Vec::with_capacity(Block::LIMIT), scope: PhantomData };
        let output = build(&mut p)?;
        Block::branch(&p.blocks, usize::from(output.0))
    }
}

impl<'id> Program<'id> {
    fn add(&mut self, mut b: Block) -> Result<Wire<'id>, String> {
        if self.blocks.len() >= Block::LIMIT {
            return Err("A program can contain up to 128 blocks.".into());
        }
        let index = self.blocks.len();
        b.name = format!("{}{}", b.op.name(), index);
        self.blocks.push(b);
        Ok(Wire(index as u8, self.scope))
    }

    /// Read one declared input using an empty array or connect a fixed number of earlier wires.
    pub fn apply<const N: usize>(&mut self, op: Op, inputs: [Wire<'id>; N]) -> Result<Wire<'id>, String> {
        if matches!(op, Op::Value | Op::Vector | Op::Slider | Op::Color) {
            return Err("Use scalar, vector, control or color to supply a value.".into());
        }
        if N != op.ports().len() {
            return Err(format!("{} expects {} inputs, got {N}.", op.name(), op.ports().len()));
        }
        let mut b = Block::new("", op);
        for (slot, wire) in b.inputs.iter_mut().zip(inputs) {
            *slot = wire.0;
        }
        self.add(b)
    }

    /// A constant broadcast to the three channels.
    pub fn scalar(&mut self, value: f32) -> Result<Wire<'id>, String> {
        self.constant(Op::Value, [value; 3])
    }

    /// An XYZ or RGB constant.
    pub fn vector(&mut self, value: [f32; 3]) -> Result<Wire<'id>, String> {
        self.constant(Op::Vector, value)
    }

    fn constant(&mut self, op: Op, value: [f32; 3]) -> Result<Wire<'id>, String> {
        if !value.iter().all(|v| v.abs() <= 65536.0) {
            return Err("Use finite components within ±65536.".into());
        }
        let mut b = Block::new("", op);
        b.value = value;
        self.add(b)
    }

    /// Expose one slider, integer, switch or choice. Choices use indices starting at zero.
    pub fn control(&mut self, label: &str, kind: ControlKind, default: f32, range: RangeInclusive<f32>) -> Result<Wire<'id>, String> {
        let (min, max) = range.into_inner();
        if !kind.accepts(min, max, default) || min >= max || min.abs() > 65536.0 || max.abs() > 65536.0 {
            return Err(format!("Check the range and default for {label}."));
        }
        let mut b = Block::new("", Op::Slider);
        b.value = [default, min, max];
        kind.expression(b.value, label)?;
        b.kind = kind;
        b.label = label.into();
        self.add(b)
    }

    /// A continuous host slider.
    pub fn slider(&mut self, label: &str, default: f32, range: RangeInclusive<f32>) -> Result<Wire<'id>, String> {
        self.control(label, ControlKind::Continuous, default, range)
    }

    /// An editable RGB value in the unit cube.
    pub fn color(&mut self, label: &str, rgb: [f32; 3]) -> Result<Wire<'id>, String> {
        if !crate::controls::label_ok(label) || label.contains("  ") || !rgb.iter().all(|x| (0.0..=1.0).contains(x)) {
            return Err("Use a control label and RGB components in 0–1.".into());
        }
        let mut b = Block::new("", Op::Color);
        b.value = rgb;
        b.label = label.into();
        self.add(b)
    }

    /// A normalized XY handle backed by two editable sliders. Z is zero.
    pub fn point(&mut self, label: &str, xy: [f32; 2]) -> Result<Wire<'id>, String> {
        if !crate::controls::label_ok(label) {
            return Err("Name the point.".into());
        }
        let count = self.blocks.len();
        let result = (|| {
            let x = self.slider(&format!("{label} X"), xy[0], 0.0..=1.0)?;
            let y = self.slider(&format!("{label} Y"), xy[1], 0.0..=1.0)?;
            let zero = self.scalar(0.0)?;
            self.apply(Op::Join, [x, y, zero])
        })();
        if result.is_err() {
            self.blocks.truncate(count);
        }
        result
    }
}
