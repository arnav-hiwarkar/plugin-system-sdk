//! Author-only expressions. Lower into ordinary Blocks, with no interpreter in a host.
use super::{
    Draft, Node, Recipe, Reference, assignment,
    blocks::{Block, Op},
    number,
};
use std::collections::BTreeMap;
mod functions;
use functions::{Functions, MAX_ARGS, identifier};

#[derive(Default)]
struct Lower {
    functions: Functions,
    nodes: Vec<Block>,
    names: BTreeMap<String, u8>,
    indices: BTreeMap<String, u8>,
    steps: usize,
    layout: BTreeMap<String, crate::ControlStyle>,
}
type Result<T> = std::result::Result<T, String>;

impl Draft {
    pub const MAX_LIVE_BYTES: usize = 16384;

    /// Expand a craft.live.1 file into editable blocks. Only the returned graph is packaged.
    pub fn from_live(id: &str, source: &[u8]) -> Result<Self> {
        if source.len() > Self::MAX_LIVE_BYTES {
            return Err("Use up to 16 KiB of formula source.".into());
        }
        let source = std::str::from_utf8(source).map_err(|_| "Use UTF-8 source.")?;
        let mut lines = source.lines().enumerate().filter_map(|(i, l)| {
            let l = l.split('#').next()?.trim();
            (!l.is_empty()).then_some((i + 1, l))
        });
        let header =
            lines.next().and_then(|(_, l)| l.strip_prefix("craft.live.1 ")).ok_or("Start with craft.live.1 and an operation, for example Grade.")?;
        let op = Reference::ALL
            .iter()
            .find(|op| op.name().eq_ignore_ascii_case(header.trim()))
            .ok_or("Unknown operation. Try Grade, Portrait, Formation, Beacon, Pulse or Dialogue.")?;
        let mut lines = lines.collect::<Vec<_>>();
        let (n, output) =
            lines.pop().and_then(|(i, l)| l.strip_prefix("return ").map(|e| (i, e))).ok_or("Finish with return and the output expression.")?;
        let mut lower = Lower::default();
        let body = lower.functions.declarations(&lines)?;
        lower.functions.add_helpers();
        lower.run(&lines[body..], 0)?;
        let out = lower.expr(output).map_err(|e| format!("Line {n}. {e}"))?;
        let blocks = Block::branch(&lower.nodes, usize::from(out))?;
        lower.check_unused()?;
        let mut draft = Draft::from(Recipe::new(id, [1, 0, 0], op.defaults())?).with_blocks(&blocks)?;
        draft.layout = lower.layout;
        draft.recipe()?.pack()?;
        Ok(draft)
    }
}

impl Lower {
    fn emit(&mut self, mut b: Block) -> Result<u8> {
        // Identical pure inputs may share a register. Never merge separate artist controls.
        if !matches!(b.op, Op::Slider | Op::Color) {
            // Match a reversed pair without rewriting the first occurrence.
            // Keep every rounding/clamping boundary and the original grouping.
            let [left, right, unused] = b.inputs;
            let symmetric = matches!(b.op, Op::Add | Op::Mul);
            if let Some(i) = self.nodes.iter().position(|x| {
                x.op == b.op
                    && (x.inputs == b.inputs || (symmetric && x.inputs == [right, left, unused]))
                    && x.value.map(f32::to_bits) == b.value.map(f32::to_bits)
            }) {
                return Ok(i as u8);
            }
        }
        if self.nodes.len() >= Block::LIMIT {
            return Err(format!("Reduce repetitions or operations to fit {} blocks.", Block::LIMIT));
        }
        let i = self.nodes.len() as u8;
        b.name = format!("{}{i}", b.op.name());
        self.nodes.push(b);
        Ok(i)
    }
    fn scalar(&mut self, v: f32) -> Result<u8> {
        let mut b = Block::new("", Op::Value);
        b.value = [v; 3];
        self.emit(b)
    }
    fn apply(&mut self, op: Op, args: &[u8]) -> Result<u8> {
        let mut b = Block::new("", op);
        if matches!(op, Op::Value | Op::Vector | Op::Slider | Op::Color) || args.len() != op.ports().len() {
            return Err(format!("Check inputs to {}. Use literals, join or param for values.", op.name()));
        }
        b.inputs[..args.len()].copy_from_slice(args);
        self.emit(b)
    }
    fn parameter(&mut self, def: &str) -> Result<u8> {
        let (mut sliders, mut colors) = (vec![], vec![]);
        let (_, Node::Constant(v)) = assignment(def, &[], &mut sliders, &mut colors)? else {
            return Err("Expected a control declaration.".into());
        };
        let mut b = Block::new("", Op::Slider);
        if let Some(s) = sliders.pop() {
            b.label = s.label;
            b.kind = s.kind;
            b.value = [v[0], s.min, s.max];
        } else if let Some(c) = colors.pop() {
            b.op = Op::Color;
            b.label = c.label;
            b.value = v
        } else {
            return Err("Use param with slider, integer, toggle, choice or color.".into());
        }
        self.emit(b)
    }
    fn view(&mut self, spec: &str) -> Result<()> {
        let mut parts = spec.split('|').map(str::trim);
        let mut words = parts.next().unwrap_or_default().split_whitespace();
        let name = words.next().ok_or("Expected view name style.")?;
        let view = words.next().ok_or("Choose a widget such as dial or pad.")?;
        let block =
            self.names.get(name).map(|i| &self.nodes[usize::from(*i)]).filter(|b| b.op == Op::Slider).ok_or("Name an earlier scalar parameter.")?;
        let style = crate::ControlStyle {
            view: serde_json::from_value(serde_json::Value::String(view.into()))
                .map_err(|_| "Choose auto, dial, pad, curve, meter, button or segments.")?,
            tab: parts.next().unwrap_or_default().into(),
            hint: parts.next().unwrap_or_default().into(),
            group: parts.next().unwrap_or_default().into(),
            ..Default::default()
        };
        if words.next().is_some() || parts.next().is_some() || self.layout.contains_key(&block.label) {
            return Err("Use one view per control with optional | tab | hint | group.".into());
        }
        self.layout.insert(block.label.clone(), style);
        Ok(())
    }
    fn run(&mut self, mut lines: &[(usize, &str)], depth: usize) -> Result<()> {
        while let Some((&(n, l), tail)) = lines.split_first() {
            lines = tail;
            self.steps += 1;
            if self.steps > 256 {
                return Err(format!("Line {n}. Exceeds 256 expanded statements."));
            }
            if let Some(count) = l.strip_prefix("repeat ") {
                if depth >= 4 {
                    return Err(format!("Line {n}. Nest at most four repeat blocks."));
                }
                let mut words = count.split_whitespace();
                let count = words
                    .next()
                    .and_then(|v| v.parse::<u8>().ok())
                    .filter(|v| (1..=32).contains(v))
                    .ok_or_else(|| format!("Line {n}. Repeat 1 to 32 times."))?;
                let index = match (words.next(), words.next(), words.next()) {
                    (None, None, None) => None,
                    (Some("as"), Some(name), None) if identifier(name) => {
                        if self.names.contains_key(name) || self.indices.contains_key(name) {
                            return Err(format!("Line {n}. Choose a fresh repeat index instead of {name}."));
                        }
                        Some(name)
                    }
                    _ => return Err(format!("Line {n}. Use repeat 4 or repeat 4 as i.")),
                };
                let mut level = 1;
                let end = lines
                    .iter()
                    .position(|(_, l)| {
                        if l.starts_with("repeat ") {
                            level += 1
                        }
                        if *l == "end" {
                            level -= 1
                        }
                        level == 0
                    })
                    .filter(|i| *i > 0)
                    .ok_or_else(|| format!("Line {n}. Add a repeat body and end."))?;
                for i in 0..count {
                    if let Some(name) = index {
                        self.indices.insert(name.to_owned(), i);
                    }
                    self.run(&lines[..end], depth + 1)?;
                }
                if let Some(name) = index {
                    self.indices.remove(name);
                }
                lines = &lines[end + 1..];
                continue;
            }
            if let Some(spec) = l.strip_prefix("view ") {
                if depth != 0 {
                    return Err(format!("Line {n}. Declare views outside repeat."));
                }
                self.view(spec).map_err(|e| format!("Line {n}. {e}"))?;
                continue;
            }
            let param = l.strip_prefix("param ");
            let (name, rhs) = param.unwrap_or(l).split_once('=').ok_or_else(|| format!("Line {n}. Expected name = expression."))?;
            let name = name.trim();
            if !identifier(name) {
                return Err(format!("Line {n}. Use a short variable name beginning with a letter."));
            }
            if self.indices.contains_key(name) {
                return Err(format!("Line {n}. Repeat index {name} is read-only."));
            }
            let value = if let Some(def) = param {
                if depth > 0 || self.names.contains_key(name) {
                    return Err(format!("Line {n}. Declare controls once outside repeat."));
                }
                self.parameter(def)
            } else {
                self.expr(rhs)
            }
            .map_err(|e| format!("Line {n}. {e}"))?;
            self.names.insert(name.to_string(), value);
        }
        Ok(())
    }
    fn expr(&mut self, s: &str) -> Result<u8> {
        self.expression_at(s, 0)
    }
    fn expression_at(&mut self, s: &str, depth: usize) -> Result<u8> {
        let mut p = Parser { graph: self, rest: s };
        let out = p.expression(0, depth)?;
        if !p.rest.trim().is_empty() {
            return Err("Unexpected text after expression.".into());
        }
        Ok(out)
    }
}
struct Parser<'a, 's> {
    graph: &'a mut Lower,
    rest: &'s str,
}
impl Parser<'_, '_> {
    fn take(&mut self, c: char) -> bool {
        if let Some(rest) = self.rest.trim_start().strip_prefix(c) {
            self.rest = rest;
            true
        } else {
            false
        }
    }
    fn close(&mut self) -> Result<()> {
        if self.take(')') { Ok(()) } else { Err("Expected a closing parenthesis.".into()) }
    }
    fn expression(&mut self, min: u8, depth: usize) -> Result<u8> {
        if depth > 24 {
            return Err("Use fewer nested expressions.".into());
        }
        let mut left = if self.take('-') {
            let x = self.expression(3, depth + 1)?;
            let zero = self.graph.scalar(0.)?;
            self.graph.apply(Op::Sub, &[zero, x])?
        } else if self.take('(') {
            let x = self.expression(0, depth + 1)?;
            self.close()?;
            x
        } else {
            self.atom(depth)?
        };
        loop {
            let (op, prec) = match self.rest.trim_start().as_bytes().first() {
                Some(b'+') => (Op::Add, 1),
                Some(b'-') => (Op::Sub, 1),
                Some(b'*') => (Op::Mul, 2),
                Some(b'/') => (Op::Div, 2),
                _ => break,
            };
            if prec < min {
                break;
            }
            self.rest = &self.rest.trim_start()[1..];
            let right = self.expression(prec + 1, depth + 1)?;
            left = self.graph.apply(op, &[left, right])?;
        }
        Ok(left)
    }
    fn atom(&mut self, depth: usize) -> Result<u8> {
        let s = self.rest.trim_start();
        let n = s.bytes().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.')).count();
        if n == 0 {
            return Err("Expected a number, name or operation.".into());
        }
        let (name, rest) = s.split_at(n);
        self.rest = rest;
        if name.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
            return self.graph.scalar(number(name)?);
        }
        if !self.take('(') {
            // Materialize only on use, in the same order as literal unrolling.
            // Function bodies see only their explicit arguments.
            if !self.graph.functions.in_body()
                && let Some(&i) = self.graph.indices.get(name)
            {
                return self.graph.scalar(f32::from(i));
            }
            return self.graph.names.get(name).copied().ok_or_else(|| format!("Define {name} first."));
        }
        let op = Op::ALL.iter().copied().find(|o| o.name() == name);
        let count = match op {
            Some(op) => {
                if self.graph.functions.in_body() && (op.ports().is_empty() || matches!(op, Op::Offset | Op::Outputs)) {
                    return Err(format!("Pass inputs explicitly and keep {name} outside functions."));
                }
                op.ports().len()
            }
            None => self.graph.functions.arity(name)?,
        };
        let mut args = [0; MAX_ARGS];
        for (i, slot) in args[..count].iter_mut().enumerate() {
            if i > 0 && !self.take(',') {
                return Err(format!("Separate the {count} inputs to {name} with commas."));
            }
            *slot = self.expression(0, depth + 1)?;
        }
        self.close()?;
        match op {
            Some(op) => self.graph.apply(op, &args[..count]),
            None => self.graph.inline(name, &args[..count], depth + 1),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compile(text: &str) -> Result<Draft> {
        Draft::from_live("studio.test.live", format!("craft.live.1 Grade\n{text}").as_bytes())
    }

    #[test]
    fn computes_real_channels_and_shares_constant_subexpressions() {
        let draft = compile("a = source()\nrepeat 3\n a = a * 0.5 + 0.125\nend\nreturn a").unwrap();
        let field = draft.recipe().unwrap().field.unwrap();
        assert_eq!(field.nodes.len(), 9);
        let mut pixels = [[0., 0.5, 1.]];
        field.prepare(1, 1).unwrap().row(0, &mut pixels).unwrap();
        assert_eq!(pixels, [[0.21875, 0.28125, 0.34375]]);
    }
    #[test]
    fn separate_controls_and_drop_unused_reads() {
        let draft = compile("unused = reference()\nparam a = slider 0.25 0 1 Lift\nparam b = slider 0.25 0 1 Gain\nreturn a + b * source()").unwrap();
        let r = draft.recipe().unwrap();
        assert_eq!(r.sliders.len(), 2);
        assert!(!r.field.unwrap().uses_reference());
        assert!(compile("return reference()").is_err());
        assert!(compile("view missing dial\nreturn source()").is_err());
        assert!(compile("param a = slider 0.5 0 1 Amount\nview a pad\nreturn a").is_err());
    }
    #[test]
    fn limits_are_checked_during_lowering() {
        for bad in [
            "return sin(1,2)",
            "return load(0)",
            "return 1e9999",
            "return 1 /",
            "repeat 33\na = 0\nend\nreturn a",
            "repeat 32\nrepeat 32\na = 0\nend\nend\nreturn a",
            "a = 1\nrepeat 32\na = sin(sin(sin(sin(a))))\nend\nreturn a",
        ] {
            assert!(compile(bad).is_err(), "{bad}");
        }
        assert!(compile(&format!("return {}1", "-".repeat(4096))).is_err());
        assert!(compile(&" ".repeat(Draft::MAX_LIVE_BYTES)).is_err());
    }
    #[test]
    fn nested_calls_match_hand_inlining_and_preserve_controls() {
        let defs = "fn pair(x, y) = shift(x, y) + shift(y, x)\nfn shift(v, by) = v * 2 + by";
        let inputs = "param x = slider 0.25 0 1 Lift\nparam y = slider 0.25 0 1 Gain";
        let actual = compile(&format!("{defs}\n{inputs}\nreturn pair(y, x) + x")).unwrap();
        let manual = compile(&format!("{inputs}\nreturn (y * 2 + x) + (x * 2 + y) + x")).unwrap();
        assert_eq!(actual.recipe().unwrap().pack().unwrap(), manual.recipe().unwrap().pack().unwrap());
        assert!(compile("fn = 0.5\nreturn fn * source()").is_ok());
    }

    #[test]
    fn repeated_calls_update_values_without_capturing_names() {
        let draft = compile("fn half(a) = a / 2\na = source()\nrepeat 2\na = half(half(a))\nend\nreturn a").unwrap();
        let field = draft.recipe().unwrap().field.unwrap();
        let mut pixels = [[0.25, 0.5, 1.]];
        field.prepare(1, 1).unwrap().row(0, &mut pixels).unwrap();
        assert_eq!(pixels, [[0.015625, 0.03125, 0.0625]]);
    }

    #[test]
    fn functions_are_closed_and_all_definitions_are_checked() {
        for bad in [
            "fn f(a) = f(a)\nreturn f(1)",
            "fn f(a) = g(a)\nfn g(a) = f(a)\nreturn source()",
            "fn f(a) = missing(a)\nreturn source()",
            "fn f(a) = a + b\nb = 1\nreturn f(0)",
            "fn f(a) = g(0)\nfn g(b) = a\nreturn f(1)",
            "fn f() = source()\nreturn f()",
            "fn f(a) = offset(a)\nreturn source()",
            "fn f(a,a) = a\nreturn f(1,2)",
            "fn f(a) = a\nfn f(b) = b\nreturn f(1)",
            "fn sin(a) = a\nreturn sin(1)",
            "fn f(a) = a\nreturn f(1,2)",
            "fn f(a,b) = a\nreturn f(1)",
            "fn f(a,b,c,d,e,f,g,h,i) = a\nreturn source()",
            "repeat 2\nfn f(a) = a\nend\nreturn source()",
        ] {
            assert!(compile(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn expansion_is_bounded_even_when_calls_emit_no_new_nodes() {
        let mut tree = String::from("fn f0(a) = a\n");
        for i in 0..12 {
            tree.push_str(&format!("fn f{}(a) = f{i}(f{i}(a))\n", i + 1));
        }
        assert!(compile(&format!("{tree}return f12(1)")).unwrap_err().contains("nested expressions"));
        assert!(compile(&format!("{tree}b = f11(1)\nreturn f11(b)")).unwrap_err().contains("4096"));
        let padded = format!("fn identity(a) = {}a\nrepeat 32\nb = identity(1)\nend\nreturn b", " ".repeat(9000));
        assert!(compile(&padded).unwrap_err().contains("256 KiB"));
        let mut chain = String::from("fn f0(a) = a\n");
        for i in 0..25 {
            chain.push_str(&format!("fn f{}(a) = f{i}(a)\n", i + 1));
        }
        assert!(compile(&format!("{chain}return f25(1)")).is_err());
    }

    fn pixel(text: &str, input: [f32; 3]) -> [f32; 3] {
        let field = compile(text).unwrap().recipe().unwrap().field.unwrap();
        let mut pixels = [input];
        field.prepare(1, 1).unwrap().row(0, &mut pixels).unwrap();
        pixels[0]
    }

    #[test]
    fn reversed_pairs_share_only_symmetric_work() {
        let draft = compile("a = source()\nb = 0.5\nreturn join((a+b)*(b+a), (a*b)+(b*a), (a-b)-(b-a))").unwrap();
        let blocks = draft.blocks().unwrap();
        assert_eq!(blocks.len(), 10); // Two inputs, four shared arithmetic blocks, three subtractions and a join.
        for op in [Op::Mul, Op::Add] {
            let shared = blocks.iter().find(|b| b.op == op && b.inputs[0] == b.inputs[1]).unwrap();
            assert_ne!(blocks[usize::from(shared.inputs[0])].op, op);
        }
        assert_eq!(pixel("a = source()\nb = 0.5\nreturn join(a-b, b-a, (b/a)/(a/b))", [1.; 3]), [0.5, 0., 0.25]);
        // A half-ulp disappears when added to one, but survives when subtracted from one.
        let tiny = f32::EPSILON / 2.;
        assert_eq!(pixel("a = source()\nreturn join((1+a)-1, (a+1)-1, 1+(a-1))", [tiny; 3]), [0., 0., tiny]);
    }

    #[test]
    fn repeated_expressions_keep_distinct_control_inputs() {
        let draft = compile("param a = color 0.2 0.3 0.4 First\nparam b = color 0.2 0.3 0.4 Second\nreturn (a * source()) + (source() * b)").unwrap();
        let r = draft.recipe().unwrap();
        assert_eq!(r.colors.len(), 2);
        assert_ne!(r.colors[0].node, r.colors[1].node);
        assert_eq!(draft.blocks().unwrap().iter().filter(|b| b.op == Op::Mul).count(), 2);
    }

    #[test]
    fn helpers_match_native_math_and_respect_user_definitions() {
        let c = [0., 0.5, 1.];
        assert_eq!(pixel("return remap(source(), 0.75, 0.25, 0, 1)", c), [1., 0.5, 0.]);
        assert_eq!(pixel("return remap(source(), 0.5, 0.5, 0.25, 1)", c), [0.25; 3]);
        assert_eq!(pixel("fn remap(v) = 1 - v\nreturn remap(source())", c), [1., 0.5, 0.]);
        let helpers = "p = rotate_about(source(), 0.5, 0.7)\nd = capsule(p, 0, 1, 0.2)\nreturn band(d, 0, 0.01, 0.5)";
        let manual = "p = rotate(source() - 0.5, 0.7) + 0.5\nd = segment(p, 0, 1) - 0.2\nreturn 1 - smooth(0.01, 0.5, abs(d - 0))";
        for input in [c, [0.3, 0.4, 0.7], [0.5; 3]] {
            assert_eq!(pixel(helpers, input).map(f32::to_bits), pixel(manual, input).map(f32::to_bits));
        }
        assert!(compile("return band(source(), 0, 1)").is_err());
        assert!(compile("a = source()\nrepeat 32\na = band(a, 0, 0.1, 1)\nend\nreturn a").unwrap_err().contains("blocks"));
    }

    #[test]
    fn indexed_folds_match_literal_expansion_and_round_trip() {
        let defs = "fn accumulate(acc, i, j, c) = acc + select(ge(c, (2*i+j)/4), 0.25, 0)\na = 0";
        let indexed = compile(&format!("{defs}\nrepeat 2 as i\nrepeat 2 as j\na = accumulate(a,i,j,source())\nend\nend\nreturn a")).unwrap();
        let mut manual = defs.to_owned();
        for (i, j) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            manual.push_str(&format!("\na = accumulate(a,{i},{j},source())"));
        }
        let expected = compile(&format!("{manual}\nreturn a")).unwrap().recipe().unwrap().pack().unwrap();
        assert_eq!(indexed.recipe().unwrap().pack().unwrap(), expected);
        assert_eq!(Draft::read(&indexed.source().unwrap()).unwrap().recipe().unwrap().pack().unwrap(), expected);
        let reuse = "a = 0\nrepeat 2 as i\nrepeat 2\na = a + i\nend\nend\nrepeat 2 as i\na = a + i\nend\nreturn a/4";
        assert_eq!(pixel(reuse, [0.; 3]), [0.75; 3]);
    }

    #[test]
    fn indexed_scopes_are_closed_and_bounded() {
        for bad in [
            "repeat 2 as i\na = i\nend\nreturn i",
            "repeat 2 as i\ni = 0\nend\nreturn 0",
            "i = 0\nrepeat 2 as i\na = i\nend\nreturn a",
            "repeat 2 as i\nrepeat 2 as i\na = i\nend\nend\nreturn a",
            "fn f() = i\nrepeat 2 as i\na = f()\nend\nreturn a",
            "repeat 2 as i\na = i\nreturn a",
            "repeat 2 as i\nend\nreturn 0",
            "repeat 2 as i\na = i\nend\nend\nreturn a",
            "return select(1, 0)",
            "return select(1, source(), reference())",
        ] {
            assert!(compile(bad).is_err(), "{bad}");
        }
        for spec in ["0 as i", "33 as i", "a as i", "2 as", "2 as 3", "2 as i j", "2 i"] {
            assert!(compile(&format!("a = 1\nrepeat {spec}\na = 0\nend\nreturn a")).is_err(), "{spec}");
        }
        assert!(compile("repeat 32 as i\nrepeat 32 as j\na = 0\nend\nend\nreturn a").unwrap_err().contains("256"));
        assert!(compile("a = source()\nrepeat 32 as i\na = select(gt(a,i),a,i)\nend\nreturn a").unwrap_err().contains("blocks"));
    }

    #[test]
    fn predicates_compare_each_lane_including_ties() {
        let rgb = [0.25, 0.5, 0.75];
        for (op, expected) in
            [("lt", [1., 0., 0.]), ("le", [1., 1., 0.]), ("gt", [0., 0., 1.]), ("ge", [0., 1., 1.]), ("eq", [0., 1., 0.]), ("ne", [1., 0., 1.])]
        {
            assert_eq!(pixel(&format!("return {op}(source(),0.5)"), rgb), expected, "{op}");
        }
        assert_eq!(pixel("return select(source(), 0.125, 0.75)", rgb), [0.75, 0.125, 0.125]);
        assert_eq!(pixel("return select(1, source(), 32768)", [f32::EPSILON; 3]), [f32::EPSILON; 3]);
        assert_eq!(pixel("fn select(v) = v\nfn eq(v) = v\nreturn select(eq(source()))", rgb), rgb);
    }

    #[test]
    fn reductions_broadcast_and_compose_with_functions() {
        let formula = "fn votes(m) = join(all(m), any(m), count_true(m)/4)\nreturn votes(source())";
        assert_eq!(pixel(formula, [0.25, 0.5, 1.]), [0., 1., 0.5]);
        assert_eq!(pixel(formula, [0.5; 3]), [1., 1., 0.75]);
        assert_eq!(pixel(formula, [0.; 3]), [0.; 3]);
        assert_eq!(pixel("return sum_channels(source())", [0.125, 0.25, 0.5]), [0.875; 3]);
    }

    #[test]
    fn editable_samples_round_trip() {
        for src in [
            include_bytes!("../../../../examples/live/Indigo.live").as_slice(),
            include_bytes!("../../../../examples/live/ToneWindow.live"),
            include_bytes!("../../../../examples/live/ColorRibbon.live"),
            include_bytes!("../../../../examples/live/Ripples.live"),
            include_bytes!("../../../../examples/live/Coil.live"),
            include_bytes!("../../../../examples/live/Stabilize.live"),
            include_bytes!("../../../../examples/live/Shoulder.live"),
            include_bytes!("../../../../examples/live/EdgeSoft.live"),
            include_bytes!("../../../../examples/live/Flicker.live"),
            include_bytes!("../../../../examples/live/Globe.live"),
            include_bytes!("../../../../examples/live/OrbitPath.live"),
            include_bytes!("../../../../examples/live/SplitWash.live"),
        ] {
            let draft = Draft::from_live("studio.test.live", src).unwrap();
            let again = Draft::read(&draft.source().unwrap()).unwrap();
            assert_eq!(draft.recipe().unwrap().pack().unwrap(), again.recipe().unwrap().pack().unwrap());
        }
    }
}
