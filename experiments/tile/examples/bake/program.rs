use super::Result;
use std::fmt::Write;

pub const SOURCE_LIMIT: usize = 8192;
const REGISTERS: usize = 16;
const WORK: usize = 96;

pub struct Program {
    steps: u8,
    ops: Vec<Op>,
}

enum Op {
    Set(usize, f32),
    Unary(usize, &'static str, usize),
    Binary(usize, &'static str, usize, usize),
    Pick(usize, usize, usize, usize, usize),
}

fn register(token: &str) -> Result<usize> {
    token.strip_prefix('v').and_then(|s| s.parse().ok()).filter(|&n| n < REGISTERS).ok_or("Use v0 through v15.")
}

impl Program {
    pub fn parse(input: &[u8]) -> Result<Self> {
        if input.len() > SOURCE_LIMIT || !input.is_ascii() {
            return Err("Use at most 8192 ASCII bytes.");
        }
        let source = std::str::from_utf8(input).map_err(|_| "Invalid text.")?;
        let mut lines = source.lines().map(|s| s.split('#').next().unwrap_or("").trim()).filter(|s| !s.is_empty());
        if lines.next() != Some("craft.rgb.1") {
            return Err("Expected craft.rgb.1.");
        }
        let steps = lines
            .next()
            .and_then(|s| s.strip_prefix("repeat "))
            .and_then(|s| s.parse::<u8>().ok())
            .filter(|n| (1..=32).contains(n))
            .ok_or("Use repeat 1 through 32.")?;
        let mut ops = Vec::new();
        for line in lines {
            if (ops.len() + 1) * steps as usize > WORK {
                return Err("Use at most 96 assignments including all repetitions.");
            }
            let words = line.split_ascii_whitespace().take(8).collect::<Vec<_>>();
            let op = match words.as_slice() {
                [dst, "=", "value", v] => {
                    let n = v.parse::<f32>().ok().filter(|x| (-64.0..=64.0).contains(x)).ok_or("Use a finite value from -64 to 64.")?;
                    Op::Set(register(dst)?, n)
                }
                [dst, "=", name, a] => {
                    let name = match *name {
                        "abs" => "abs",
                        "neg" => "neg",
                        "floor" => "floor",
                        "ceil" => "ceil",
                        "sqrt" => "sqrt",
                        "round" => "nearest",
                        _ => return Err("Unknown unary operator."),
                    };
                    Op::Unary(register(dst)?, name, register(a)?)
                }
                [dst, "=", name, a, b] => {
                    let name = match *name {
                        "add" => "add",
                        "sub" => "sub",
                        "mul" => "mul",
                        "div" => "div",
                        "min" => "min",
                        "max" => "max",
                        _ => return Err("Unknown binary operator."),
                    };
                    Op::Binary(register(dst)?, name, register(a)?, register(b)?)
                }
                [dst, "=", "pick", a, b, c, d] => Op::Pick(register(dst)?, register(a)?, register(b)?, register(c)?, register(d)?),
                _ => return Err("Use one assignment per line, for example v3 = mul v0 v1."),
            };
            ops.push(op);
        }
        if ops.is_empty() {
            return Err("Supply at least one assignment.");
        }
        Ok(Self { steps, ops })
    }

    pub fn assignments(&self) -> usize {
        self.ops.len() * self.steps as usize
    }

    pub fn encode(&self) -> Result<Vec<u8>> {
        let mut code = String::from(
            "(module (memory (export \"memory\") 1 1)
            (func (export \"craft_tile_ptr_v1\") (result i32) i32.const 0)
            (func (export \"craft_tile_run_v1\") (param $w i32) (param $h i32) (result i32)
            (local $i i32) (local $step i32)",
        );
        for i in 0..REGISTERS {
            let _ = write!(code, " (local $v{i} f32)");
        }
        code.push_str(" (loop $samples ");
        for i in 0..3 {
            let _ = write!(code, " (local.set $v{i} (f32.load offset={} (local.get $i)))", i * 4);
        }
        for i in 3..REGISTERS {
            let _ = write!(code, " (local.set $v{i} (f32.const 0))");
        }
        let _ = write!(code, " (local.set $step (i32.const {})) (loop $iterate ", self.steps);
        for op in &self.ops {
            let _ = match op {
                Op::Set(i, v) => write!(code, " (local.set $v{i} (f32.const {v:?}))"),
                Op::Unary(i, name, a) => write!(code, " (local.set $v{i} (f32.{name} (local.get $v{a})))"),
                Op::Binary(i, name, a, b) => write!(code, " (local.set $v{i} (f32.{name} (local.get $v{a}) (local.get $v{b})))"),
                Op::Pick(i, a, b, c, d) => {
                    write!(code, " (local.set $v{i} (select (local.get $v{c}) (local.get $v{d}) (f32.lt (local.get $v{a}) (local.get $v{b}))))")
                }
            };
        }
        code.push_str(" (br_if $iterate (local.tee $step (i32.sub (local.get $step) (i32.const 1)))))");
        for i in 0..3 {
            let _ = write!(code, " (f32.store offset={} (local.get $i) (local.get $v{i}))", i * 4);
        }
        code.push_str(" (br_if $samples (i32.lt_u (local.tee $i (i32.add (local.get $i) (i32.const 16))) (i32.mul (i32.mul (local.get $w) (local.get $h)) (i32.const 16))))) (i32.const 1)))");
        wat::parse_str(code).map_err(|_| "Cannot encode the numeric program.")
    }
}
