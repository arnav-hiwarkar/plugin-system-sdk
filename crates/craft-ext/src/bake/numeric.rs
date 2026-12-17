use super::{Result, evaluate_legacy, formula::Expression, legacy};

pub(super) use legacy::SOURCE_LIMIT;

const WORK: usize = 512;
const DEPTH: usize = 8;
pub(super) const SLOTS: usize = 32;

pub(super) enum Program {
    Registers(legacy::Program),
    Formula(Block),
}

pub(super) struct Block {
    body: Vec<Statement>,
    cost: usize,
}

#[derive(Clone, Copy)]
pub(super) struct Array {
    start: usize,
    len: usize,
}

impl Array {
    pub(super) fn index(self, value: f32) -> Result<usize> {
        if !(0.0..self.len as f32).contains(&value) || value.fract() != 0.0 {
            return Err("Use a whole array index from zero through length minus one.");
        }
        Ok(self.start + value as usize)
    }
}

#[derive(Clone, Copy)]
pub(super) enum Binding {
    Scalar(usize),
    Array(Array),
}

type Names<'a> = Vec<(&'a str, Binding)>;

enum Statement {
    Clear(Array),
    Store(Array, Expression, Expression),
    Assign(usize, Expression),
    Repeat(usize, usize, Block),
    If(Expression, Block, Option<Block>),
}

impl Program {
    pub(super) fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > SOURCE_LIMIT || !bytes.iter().all(|&b| b.is_ascii_graphic() || matches!(b, b' ' | b'\t' | b'\r' | b'\n')) {
            return Err("Use at most 8192 ASCII bytes.");
        }
        let source = std::str::from_utf8(bytes).map_err(|_| "Invalid text.")?;
        let mut lines = source.lines().map(|s| s.split('#').next().unwrap_or("").trim()).filter(|s| !s.is_empty()).peekable();
        match lines.next() {
            Some("craft.rgb.1") => legacy::Program::parse(bytes).map(Self::Registers),
            Some("craft.rgb.2") => {
                let mut names = vec![("r", Binding::Scalar(0)), ("g", Binding::Scalar(1)), ("b", Binding::Scalar(2))];
                let block = Block::parse(&mut lines, &mut names, 0)?;
                if lines.next().is_some() {
                    return Err("Unexpected else or end.");
                }
                Ok(Self::Formula(block))
            }
            _ => Err("Expected craft.rgb.1 or craft.rgb.2."),
        }
    }

    pub(super) fn assignments(&self) -> usize {
        match self {
            Self::Registers(program) => program.assignments(),
            Self::Formula(block) => block.cost,
        }
    }

    pub(super) fn evaluate(&self, pixel: [f32; 4]) -> Result<[f32; 4]> {
        match self {
            Self::Registers(program) => evaluate_legacy(program, pixel),
            Self::Formula(block) => {
                let mut slots = [0.0; SLOTS];
                slots[..3].copy_from_slice(&pixel[..3]);
                block.run(&mut slots)?;
                Ok([slots[0], slots[1], slots[2], pixel[3]])
            }
        }
    }
}

fn define<'a>(names: &mut Names<'a>, name: &'a str, len: Option<usize>) -> Result<usize> {
    let start = names.last().map_or(0, |(_, binding)| match binding {
        Binding::Scalar(i) => i + 1,
        Binding::Array(a) => a.start + a.len,
    });
    if len.unwrap_or(1) > SLOTS - start {
        return Err("Use at most 32 live slots including r, g, b, loop counters and array elements.");
    }
    if name.len() > 32
        || !name.starts_with(|c: char| c.is_ascii_alphabetic())
        || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        || matches!(name, "if" | "else" | "end" | "repeat" | "let")
        || names.iter().any(|(n, _)| *n == name)
    {
        return Err("Choose a fresh name starting with a letter, up to 32 letters, digits or underscores.");
    }
    let binding = match len {
        Some(len) => Binding::Array(Array { start, len }),
        None => Binding::Scalar(start),
    };
    names.push((name, binding));
    Ok(start)
}

pub(super) fn binding(names: &[(&str, Binding)], name: &str) -> Result<Binding> {
    names.iter().find(|(n, _)| *n == name).map(|(_, b)| *b).ok_or("Unknown name. Declare a variable with let before using it.")
}

fn assignment<'a>(line: &'a str, names: &mut Names<'a>) -> Result<(Statement, usize)> {
    let mut brackets = 0usize;
    let split = line.find(|c| {
        match c {
            '[' => brackets += 1,
            ']' => brackets = brackets.saturating_sub(1),
            '=' if brackets == 0 => return true,
            _ => {}
        }
        false
    });
    let Some(split) = split else {
        let (name, size) = line
            .strip_prefix("let ")
            .and_then(|s| s.strip_suffix(']'))
            .and_then(|s| s.split_once('['))
            .ok_or("Expected an assignment, array declaration, repeat or if.")?;
        let len = size.trim().parse::<usize>().ok().filter(|&n| n > 0).ok_or("Declare a positive literal length, for example let taps[3].")?;
        let start = define(names, name.trim(), Some(len))?;
        return Ok((Statement::Clear(Array { start, len }), len));
    };
    let left = line[..split].trim();
    let value = Expression::parse(&line[split + 1..], names)?;
    let work = value.cost();
    let target = if let Some(name) = left.strip_prefix("let ") {
        define(names, name.trim(), None)?
    } else if let Some((name, index)) = left.split_once('[') {
        let Binding::Array(array) = binding(names, name.trim())? else {
            return Err("Only arrays take an index.");
        };
        let index = Expression::parse(index.strip_suffix(']').ok_or("Expected a closing bracket.")?, names)?;
        let work = work + index.cost() + 1;
        return Ok((Statement::Store(array, index, value), work));
    } else {
        let Binding::Scalar(target) = binding(names, left)? else {
            return Err("Supply an array index.");
        };
        target
    };
    Ok((Statement::Assign(target, value), work))
}

impl Block {
    fn parse<'a>(lines: &mut std::iter::Peekable<impl Iterator<Item = &'a str>>, names: &mut Names<'a>, depth: usize) -> Result<Self> {
        if depth > DEPTH {
            return Err("Nest at most eight repeat or if blocks.");
        }
        let scope = names.len();
        let mut body = Vec::new();
        let mut cost = 0;
        while let Some(&line) = lines.peek() {
            if matches!(line, "end" | "else") {
                break;
            }
            lines.next();
            let (statement, work) = if let Some(header) = line.strip_prefix("repeat ") {
                let mut words = header.split_ascii_whitespace();
                let count = words
                    .next()
                    .and_then(|s| s.parse::<usize>().ok())
                    .filter(|n| (1..=64).contains(n))
                    .ok_or("Use repeat 1 through 64 followed by a counter name.")?;
                let name = words.next().filter(|_| words.next().is_none()).ok_or("Use repeat 8 i followed by a body and end.")?;
                let counter = define(names, name, None)?;
                let block = Self::parse(lines, names, depth + 1)?;
                names.pop();
                if lines.next() != Some("end") {
                    return Err("Close repeat with end.");
                }
                let work = count * (1 + block.cost);
                (Statement::Repeat(counter, count, block), work)
            } else if let Some(test) = line.strip_prefix("if ") {
                let test = Expression::parse(test, names)?;
                let yes = Self::parse(lines, names, depth + 1)?;
                let no = if lines.next_if_eq(&"else").is_some() { Some(Self::parse(lines, names, depth + 1)?) } else { None };
                if lines.next() != Some("end") {
                    return Err("Close if with end.");
                }
                let work = test.cost() + yes.cost.max(no.as_ref().map_or(0, |b| b.cost));
                (Statement::If(test, yes, no), work)
            } else {
                assignment(line, names)?
            };
            cost += work;
            if cost > WORK {
                return Err("Use at most 512 assignments including expression steps, tests and loop iterations.");
            }
            body.push(statement);
        }
        names.truncate(scope);
        if body.is_empty() {
            return Err("Supply a statement in each block.");
        }
        Ok(Self { body, cost })
    }

    fn run(&self, slots: &mut [f32; SLOTS]) -> Result<()> {
        for statement in &self.body {
            match statement {
                Statement::Clear(array) => slots[array.start..array.start + array.len].fill(0.0),
                Statement::Store(array, index, expr) => {
                    let dst = array.index(index.eval(slots)?)?;
                    slots[dst] = expr.eval(slots)?;
                }
                Statement::Assign(dst, expr) => slots[*dst] = expr.eval(slots)?,
                Statement::Repeat(counter, count, body) => {
                    for i in 0..*count {
                        slots[*counter] = i as f32;
                        body.run(slots)?;
                    }
                }
                Statement::If(test, yes, no) => {
                    if test.eval(slots)? != 0.0 {
                        yes.run(slots)?;
                    } else if let Some(no) = no {
                        no.run(slots)?;
                    }
                }
            }
        }
        Ok(())
    }
}
