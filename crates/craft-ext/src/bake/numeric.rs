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

enum Statement {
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
                let mut names = vec!["r", "g", "b"];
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

fn define<'a>(names: &mut Vec<&'a str>, name: &'a str) -> Result<usize> {
    if names.len() >= SLOTS {
        return Err("Use at most 32 live names including r, g, b and loop counters.");
    }
    if name.len() > 32
        || !name.starts_with(|c: char| c.is_ascii_alphabetic())
        || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        || matches!(name, "if" | "else" | "end" | "repeat" | "let")
        || names.contains(&name)
    {
        return Err("Choose a fresh name starting with a letter, up to 32 letters, digits or underscores.");
    }
    names.push(name);
    Ok(names.len() - 1)
}

pub(super) fn slot(names: &[&str], name: &str) -> Result<usize> {
    names.iter().position(|&n| n == name).ok_or("Unknown name. Declare a variable with let before using it.")
}

impl Block {
    fn parse<'a>(lines: &mut std::iter::Peekable<impl Iterator<Item = &'a str>>, names: &mut Vec<&'a str>, depth: usize) -> Result<Self> {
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
                let counter = define(names, name)?;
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
                let (left, right) = line.split_once('=').ok_or("Expected an assignment, repeat or if.")?;
                let value = Expression::parse(right, names)?;
                let target = match left.trim().strip_prefix("let ") {
                    Some(name) => define(names, name.trim())?,
                    None => slot(names, left.trim())?,
                };
                let work = value.cost();
                (Statement::Assign(target, value), work)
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
