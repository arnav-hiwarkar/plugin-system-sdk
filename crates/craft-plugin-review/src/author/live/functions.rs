use super::{Lower, Op, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

pub(super) const MAX_ARGS: usize = 8;
const MAX_FUNCTIONS: usize = 32;
const MAX_CALLS: usize = 4096;
const MAX_BODY_BYTES: usize = 256 * 1024;

struct Function {
    line: Option<usize>,
    params: Vec<String>,
    body: String,
}

#[derive(Default)]
pub(super) struct Functions {
    definitions: BTreeMap<String, Rc<Function>>,
    active: BTreeSet<String>,
    checked: BTreeSet<String>,
    calls: usize,
    bytes: usize,
}

pub(super) fn identifier(name: &str) -> bool {
    name.len() <= 32 && name.starts_with(|c: char| c.is_ascii_alphabetic()) && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

impl Functions {
    pub(super) fn declarations(&mut self, lines: &[(usize, &str)]) -> Result<usize> {
        for (index, &(line, text)) in lines.iter().enumerate() {
            let Some(def) = text.strip_prefix("fn ").filter(|s| !s.trim_start().starts_with('=')) else {
                return Ok(index);
            };
            self.define(line, def).map_err(|e| format!("Line {line}. {e}"))?;
        }
        Ok(lines.len())
    }

    // Install after parsing declarations so existing formulas can keep their own
    // definitions. Only call native operations here, never another overridable helper.
    pub(super) fn add_helpers(&mut self) {
        let helpers: &[(&str, &[&str], &str)] = &[
            ("remap", &["v", "a", "b", "lo", "hi"], "mix(lo, hi, (v - a) / (b - a))"),
            ("rotate_about", &["p", "center", "angle"], "rotate(p - center, angle) + center"),
            ("band", &["v", "center", "inner", "outer"], "1 - smooth(inner, outer, abs(v - center))"),
            ("capsule", &["p", "a", "b", "radius"], "segment(p, a, b) - radius"),
            ("lt", &["a", "b"], "1 - step(b, a)"),
            ("le", &["a", "b"], "step(a, b)"),
            ("gt", &["a", "b"], "1 - step(a, b)"),
            ("ge", &["a", "b"], "step(b, a)"),
            ("eq", &["a", "b"], "step(a, b) * step(b, a)"),
            ("ne", &["a", "b"], "1 - step(a, b) * step(b, a)"),
            // Mask each arm separately. mix can lose a small selected value
            // when subtracting a much larger unselected one.
            ("select", &["mask", "yes", "no"], "step(0.5, mask) * yes + (1 - step(0.5, mask)) * no"),
            ("all", &["m"], "step(0.5, min(x(m), min(y(m), z(m))))"),
            ("any", &["m"], "step(0.5, max(x(m), max(y(m), z(m))))"),
            ("count_true", &["m"], "dot(step(0.5, m), 1)"),
            ("sum_channels", &["v"], "dot(v, 1)"),
        ];
        for &(name, args, body) in helpers {
            self.definitions
                .entry(name.to_owned())
                .or_insert_with(|| Rc::new(Function { line: None, params: args.iter().map(|s| (*s).to_owned()).collect(), body: body.to_owned() }));
        }
    }

    fn define(&mut self, line: usize, def: &str) -> Result<()> {
        if self.definitions.len() >= MAX_FUNCTIONS {
            return Err(format!("Declare at most {MAX_FUNCTIONS} functions."));
        }
        let syntax = "Use fn name(a, b) = expression.";
        let (head, body) = def.split_once('=').ok_or(syntax)?;
        let (name, args) = head.trim().strip_suffix(')').and_then(|h| h.split_once('(')).ok_or(syntax)?;
        let name = name.trim();
        if !identifier(name) || Op::ALL.iter().any(|o| o.name() == name) || self.definitions.contains_key(name) {
            return Err("Choose a unique function name distinct from built-in operations.".into());
        }
        let mut params: Vec<String> = Vec::new();
        if !args.trim().is_empty() {
            for arg in args.split(',').map(str::trim) {
                if !identifier(arg) || params.iter().any(|p| p == arg) || params.len() >= MAX_ARGS {
                    return Err(format!("Use up to {MAX_ARGS} distinct parameter names."));
                }
                params.push(arg.to_owned());
            }
        }
        self.definitions.insert(name.to_owned(), Rc::new(Function { line: Some(line), params, body: body.to_owned() }));
        Ok(())
    }

    pub(super) fn in_body(&self) -> bool {
        !self.active.is_empty()
    }

    pub(super) fn arity(&self, name: &str) -> Result<usize> {
        self.definitions.get(name).map(|f| f.params.len()).ok_or_else(|| format!("Unknown operation {name}."))
    }
}

impl Lower {
    pub(super) fn inline(&mut self, name: &str, args: &[u8], depth: usize) -> Result<u8> {
        let functions = &mut self.functions;
        let function = functions.definitions.get(name).cloned().ok_or("Unknown function.")?;
        functions.calls += 1;
        functions.bytes += function.body.len();
        if functions.calls > MAX_CALLS || functions.bytes > MAX_BODY_BYTES {
            return Err("Reduce function expansion to 4096 calls and 256 KiB of bodies.".into());
        }
        if !functions.active.insert(name.to_owned()) {
            return Err(format!("Recursive call to {name}."));
        }
        let locals = function.params.iter().cloned().zip(args.iter().copied()).collect();
        let caller = std::mem::replace(&mut self.names, locals);
        let result = self.expression_at(&function.body, depth);
        self.names = caller;
        self.functions.active.remove(name);
        let value = result.map_err(|e| match function.line {
            Some(line) => format!("Line {line} in {name}. {e}"),
            None => format!("In {name}. {e}"),
        })?;
        self.functions.checked.insert(name.to_owned());
        Ok(value)
    }

    pub(super) fn check_unused(&mut self) -> Result<()> {
        let names = self.functions.definitions.iter().filter(|(_, f)| f.line.is_some()).map(|(name, _)| name.clone()).collect::<Vec<_>>();
        for name in names {
            if !self.functions.checked.contains(&name) {
                self.nodes.clear();
                let zero = self.scalar(0.)?;
                let count = self.functions.arity(&name)?;
                self.inline(&name, &[zero; MAX_ARGS][..count], 1)?;
            }
        }
        Ok(())
    }
}
