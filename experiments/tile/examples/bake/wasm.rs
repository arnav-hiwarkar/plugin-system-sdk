use super::{
    Result,
    program::{Op, Program, REGISTERS},
};
use std::fmt::Write;

impl Program {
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
