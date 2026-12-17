use super::{
    Result,
    program::{Array, Binding, SLOTS, binding},
};

const TERMS: usize = 64;

enum Step {
    Number(f32),
    Read(usize),
    Load(Array, usize),
    Unary(fn(f32) -> f32, usize),
    Binary(fn(f32, f32) -> f32, usize, usize),
}

pub(super) struct Expression(Vec<Step>);

impl Expression {
    pub(super) fn parse(text: &str, names: &[(&str, Binding)]) -> Result<Self> {
        let mut parser = Parser { rest: text, names, steps: Vec::new() };
        parser.expression(0, 0)?;
        if !parser.rest.trim().is_empty() {
            return Err("Unexpected text after expression.");
        }
        Ok(Self(parser.steps))
    }

    pub(super) fn cost(&self) -> usize {
        self.0.len()
    }

    pub(super) fn eval(&self, slots: &[f32; SLOTS]) -> Result<f32> {
        let mut temp = [0.0; TERMS];
        let mut value = 0.0;
        for (i, step) in self.0.iter().enumerate() {
            value = match *step {
                Step::Number(v) => v,
                Step::Read(n) => slots[n],
                Step::Load(array, index) => slots[array.index(temp[index])?],
                Step::Unary(f, a) => f(temp[a]),
                Step::Binary(f, a, b) => f(temp[a], temp[b]),
            };
            if !value.is_finite() {
                return Err("Non-finite intermediate.");
            }
            temp[i] = value;
        }
        Ok(value)
    }
}

struct Parser<'a> {
    rest: &'a str,
    names: &'a [(&'a str, Binding)],
    steps: Vec<Step>,
}

type Binary = fn(f32, f32) -> f32;

impl Parser<'_> {
    fn push(&mut self, step: Step) -> Result<usize> {
        let index = self.steps.len();
        if index >= TERMS {
            return Err("Split expressions longer than 64 steps.");
        }
        self.steps.push(step);
        Ok(index)
    }

    fn take(&mut self, token: &str) -> bool {
        if let Some(rest) = self.rest.trim_start().strip_prefix(token) {
            self.rest = rest;
            true
        } else {
            false
        }
    }

    fn close(&mut self) -> Result<()> {
        if self.take(")") { Ok(()) } else { Err("Expected a closing parenthesis.") }
    }

    fn expression(&mut self, minimum: u8, depth: usize) -> Result<usize> {
        if depth > 16 {
            return Err("Split deeply nested expressions.");
        }
        let mut left = self.atom(depth + 1)?;
        loop {
            let (token, precedence, op): (&str, u8, Binary) = match self.rest.trim_start().as_bytes() {
                [b'<', b'=', ..] => ("<=", 1, |x, y| u8::from(x <= y) as f32),
                [b'>', b'=', ..] => (">=", 1, |x, y| u8::from(x >= y) as f32),
                [b'=', b'=', ..] => ("==", 1, |x, y| u8::from(x == y) as f32),
                [b'!', b'=', ..] => ("!=", 1, |x, y| u8::from(x != y) as f32),
                [b'<', ..] => ("<", 1, |x, y| u8::from(x < y) as f32),
                [b'>', ..] => (">", 1, |x, y| u8::from(x > y) as f32),
                [b'+', ..] => ("+", 2, |x, y| x + y),
                [b'-', ..] => ("-", 2, |x, y| x - y),
                [b'*', ..] => ("*", 3, |x, y| x * y),
                [b'/', ..] => ("/", 3, |x, y| x / y),
                [b'%', ..] => ("%", 3, |x, y| x % y),
                _ => break,
            };
            if precedence < minimum {
                break;
            }
            self.take(token);
            let right = self.expression(precedence + 1, depth + 1)?;
            left = self.push(Step::Binary(op, left, right))?;
        }
        Ok(left)
    }

    fn atom(&mut self, depth: usize) -> Result<usize> {
        if self.take("-") {
            let a = self.expression(4, depth)?;
            return self.push(Step::Unary(|x| -x, a));
        }
        if self.take("(") {
            let a = self.expression(0, depth)?;
            self.close()?;
            return Ok(a);
        }
        let text = self.rest.trim_start();
        if text.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
            let len = text.bytes().take_while(|b| b.is_ascii_digit() || *b == b'.').count();
            let n = text[..len].parse::<f32>().ok().filter(|v| *v <= 64.0).ok_or("Use decimal numbers from -64 to 64.")?;
            self.rest = &text[len..];
            return self.push(Step::Number(n));
        }
        let len = text.bytes().take_while(|b| b.is_ascii_alphanumeric() || *b == b'_').count();
        if len == 0 {
            return Err("Expected a number, name or expression.");
        }
        let name = &text[..len];
        self.rest = &text[len..];
        if !self.take("(") {
            return match binding(self.names, name)? {
                Binding::Scalar(slot) => self.push(Step::Read(slot)),
                Binding::Array(array) => {
                    if !self.take("[") {
                        return Err("Supply an array index.");
                    }
                    let index = self.expression(0, depth)?;
                    if !self.take("]") {
                        return Err("Expected a closing bracket.");
                    }
                    self.push(Step::Load(array, index))
                }
            };
        }
        let a = self.expression(0, depth)?;
        let step = if self.take(",") {
            let b = self.expression(0, depth)?;
            let op: Binary = match name {
                "min" => f32::min,
                "max" => f32::max,
                "pow" => f32::powf,
                "atan2" => f32::atan2,
                "hypot" => f32::hypot,
                _ => return Err("Unknown two-argument function."),
            };
            Step::Binary(op, a, b)
        } else {
            let op: fn(f32) -> f32 = match name {
                "abs" => f32::abs,
                "floor" => f32::floor,
                "ceil" => f32::ceil,
                "round" => f32::round_ties_even,
                "sqrt" => f32::sqrt,
                "sin" => f32::sin,
                "cos" => f32::cos,
                "exp" => f32::exp,
                "log" => f32::ln,
                "fract" => |x| x - x.floor(),
                "sat" => |x| x.clamp(0.0, 1.0),
                _ => return Err("Unknown one-argument function."),
            };
            Step::Unary(op, a)
        };
        self.close()?;
        self.push(step)
    }
}
