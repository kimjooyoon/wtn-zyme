use crate::{Op, Plan, R};
use wasm_encoder::{
    BlockType, CodeSection, CustomSection, ExportKind, ExportSection, Function, FunctionSection,
    MemArg, MemorySection, MemoryType, Module, TypeSection,
    ValType::{I32, I64},
};

impl Plan {
    pub fn wasm(&self) -> R<Vec<u8>> {
        let n = self.arity() + self.reads().len();
        let m = self.graph.roots.len();
        if n > 512 || m > 256 || self.graph.code.len() > 32_768 {
            return Err((4, n.max(m).max(self.graph.code.len())));
        }
        if self.graph.roots.iter().any(|r| !matches!(r[0], 0 | 9)) {
            return Err((26, self.effects() as usize));
        }
        let mut module = Module::new();
        let mut types = TypeSection::new();
        let mut funcs = FunctionSection::new();
        let mut exports = ExportSection::new();
        let mut code = CodeSection::new();
        let mut memory = MemorySection::new();
        types
            .ty()
            .function(std::iter::repeat_n(I64, n), std::iter::repeat_n(I64, m + 1));
        funcs.function(0);
        exports.export("0", ExportKind::Func, 0);
        code.function(&self.emit(n as u32));
        if self.reads.is_empty() && m == 1 {
            if self.graph.roots[0][0] == 9 {
                types.ty().function([I32, I32], [I32]);
                funcs.function(1);
                memory.memory(MemoryType {
                    minimum: 1,
                    maximum: Some(2),
                    memory64: false,
                    shared: false,
                    page_size_log2: None,
                });
                exports.export("memory", ExportKind::Memory, 0).export(
                    "check",
                    ExportKind::Func,
                    1,
                );
                let mut f = Function::new([(1, I32)]);
                let mut w = f.instructions();
                w.local_get(1)
                    .i32_const((8 * n) as i32)
                    .i32_ne()
                    .if_(BlockType::Empty)
                    .i32_const(0)
                    .return_()
                    .end();
                for i in 0..n {
                    w.local_get(0).i64_load(MemArg {
                        offset: (8 * i) as u64,
                        align: 0,
                        target: Default::default(),
                        ordering: None,
                    });
                }
                w.call(0)
                    .i32_wrap_i64()
                    .local_set(2)
                    .i64_eqz()
                    .local_get(2)
                    .i32_and()
                    .end();
                code.function(&f);
            } else if n == 1 {
                types.ty().function([I64], [I64]);
                funcs.function(1);
                exports.export("run", ExportKind::Func, 1);
                let mut f = Function::new([(1, I64)]);
                f.instructions()
                    .local_get(0)
                    .call(0)
                    .local_set(1)
                    .i32_wrap_i64()
                    .if_(BlockType::Empty)
                    .unreachable()
                    .end()
                    .local_get(1)
                    .end();
                code.function(&f);
            }
        }
        module.section(&types).section(&funcs);
        if !memory.is_empty() {
            module.section(&memory);
        }
        module.section(&exports).section(&code);
        let dag = rmp_serde::to_vec(&self.graph()).map_err(|_| (13, 0))?;
        module.section(&CustomSection {
            name: "0".into(),
            data: dag.into(),
        });
        Ok(module.finish())
    }

    fn emit(&self, n: u32) -> Function {
        let mut f = Function::new([(1 + self.graph.code.len() as u32, I64)]);
        let mut w = f.instructions();
        w.block(BlockType::Empty);
        let reg = |i: u64| n + 1 + i as u32;
        for (i, &Op(op, a, b)) in self.graph.code.iter().enumerate() {
            let dst = reg(i as u64);
            if matches!(op, 32..=34 | 38 | 39) {
                w.i64_const(i as i64 + 1).local_set(n);
            }
            let (x, y) = if op >= 32 {
                (reg(a), reg(u64::from(b)))
            } else {
                (0, 0)
            };
            match op {
                1 => w.i64_const(a as i64),
                10 => w.local_get(a as u32),
                16..=18 => w.local_get(self.arity() as u32 + a as u32),
                32 => {
                    w.local_get(x)
                        .local_get(y)
                        .i64_add()
                        .local_tee(dst)
                        .local_get(x)
                        .i64_lt_u()
                        .br_if(0);
                    continue;
                }
                33 => w
                    .local_get(x)
                    .local_get(y)
                    .i64_lt_u()
                    .br_if(0)
                    .local_get(x)
                    .local_get(y)
                    .i64_sub(),
                34 => w
                    .local_get(x)
                    .i64_const(-1)
                    .i64_const(1)
                    .local_get(y)
                    .local_get(y)
                    .i64_eqz()
                    .select()
                    .i64_div_u()
                    .i64_gt_u()
                    .br_if(0)
                    .local_get(x)
                    .local_get(y)
                    .i64_mul(),
                35 => w.local_get(x).local_get(y).i64_ge_u().i64_extend_i32_u(),
                36 => w
                    .local_get(x)
                    .local_get(y)
                    .local_get(x)
                    .local_get(y)
                    .i64_lt_u()
                    .select(),
                37 => w
                    .local_get(x)
                    .local_get(y)
                    .local_get(x)
                    .local_get(y)
                    .i64_gt_u()
                    .select(),
                38 | 39 => {
                    w.local_get(y).i64_eqz().br_if(0).local_get(x).local_get(y);
                    if op == 38 {
                        w.i64_div_u()
                    } else {
                        w.i64_rem_u()
                    }
                }
                40 => w.local_get(x).local_get(y).i64_eq().i64_extend_i32_u(),
                41 => w.local_get(x).local_get(y).i64_and(),
                42 => w.local_get(x).local_get(y).i64_or(),
                43 | 44 => {
                    w.local_get(x).local_get(y).i64_sub();
                    if op == 43 {
                        w.i64_const(0);
                    } else {
                        w.local_get(y).local_get(x).i64_sub();
                    }
                    w.local_get(x).local_get(y).i64_ge_u().select()
                }
                45 => w
                    .local_get(y)
                    .i64_const(0)
                    .local_get(x)
                    .i32_wrap_i64()
                    .select(),
                46 => w.local_get(x).local_get(y).i64_xor(),
                _ => unreachable!(),
            }
            .local_set(dst);
        }
        w.i64_const(0);
        for &[_, i, _] in &self.graph.roots {
            w.local_get(reg(i as u64));
        }
        w.return_().end().local_get(n);
        for _ in &self.graph.roots {
            w.i64_const(0);
        }
        w.end();
        f
    }
}
