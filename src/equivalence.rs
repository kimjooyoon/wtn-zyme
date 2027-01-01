use crate::{Op, Plan, R};
#[cfg(test)]
mod award;
#[cfg(test)]
mod checkpoint;
#[cfg(test)]
mod discovery;
#[cfg(test)]
mod evidence_pair;
#[cfg(test)]
mod floor;
#[cfg(test)]
mod folded;
use std::fmt::Write;
use wasmparser::{BlockType, Operator::*, Parser, Payload, ValType, Validator};

const ZERO: &str = "#x0000000000000000";
const ONE: &str = "#x0000000000000001";
const MAX: &str = "#xffffffffffffffff";
const BV: &str = "(_ BitVec 64)";
fn constant(n: u64) -> String {
    format!("#x{n:016x}")
}
fn flag(cond: String) -> String {
    format!("(ite {cond} {ONE} {ZERO})")
}

struct Step {
    expr: String,
    fail: String,
    state: String,
}

struct Query {
    text: String,
    count: usize,
    bad: Vec<String>,
}

impl Query {
    fn bind(&mut self, expr: String) -> String {
        let v = format!("v{}", self.count);
        self.count += 1;
        writeln!(self.text, "(define-fun {v} () {BV} {expr})").unwrap();
        v
    }

    fn source(&mut self, p: &Plan, cuts: bool) -> Vec<Step> {
        self.source_with(p, cuts, |a| format!("p{a}"))
    }

    fn source_with(&mut self, p: &Plan, cuts: bool, input: impl Fn(usize) -> String) -> Vec<Step> {
        let mut vars: Vec<String> = vec![];
        let mut steps = vec![];
        for (i, &Op(op, a, b)) in p.graph.code.iter().enumerate() {
            let mut fail = "false".to_string();
            let expr = match op {
                1 => constant(a),
                10 => input(a as usize),
                16..=18 => format!("p{}", p.arity() + a as usize),
                _ => {
                    let (x, y) = (&vars[a as usize], &vars[b as usize]);
                    fail = match op {
                        32 => format!("(bvugt {x} (bvnot {y}))"),
                        33 => format!("(bvult {x} {y})"),
                        34 => format!("(bvugt {x} (bvudiv {MAX} (ite (= {y} {ZERO}) {ONE} {y})))"),
                        38 | 39 => format!("(= {y} {ZERO})"),
                        _ => fail,
                    };
                    match op {
                        32 => format!("(bvadd {x} {y})"),
                        33 => format!("(bvsub {x} {y})"),
                        34 => format!("(bvmul {x} {y})"),
                        35 => flag(format!("(bvuge {x} {y})")),
                        36 => format!("(ite (bvule {x} {y}) {x} {y})"),
                        37 => format!("(ite (bvuge {x} {y}) {x} {y})"),
                        38 => format!("(bvudiv {x} {y})"),
                        39 => format!("(bvurem {x} {y})"),
                        40 => flag(format!("(= {x} {y})")),
                        41 => flag(format!("(and (= {x} {ONE}) (= {y} {ONE}))")),
                        42 => flag(format!("(or (= {x} {ONE}) (= {y} {ONE}))")),
                        43 => format!("(ite (bvult {x} {y}) {ZERO} (bvsub {x} {y}))"),
                        44 => format!("(ite (bvult {x} {y}) (bvsub {y} {x}) (bvsub {x} {y}))"),
                        45 => format!("(ite (= {x} {ONE}) {y} {ZERO})"),
                        46 => flag(format!("(distinct {x} {y})")),
                        _ => unreachable!(),
                    }
                }
            };
            let expr = self.bind(expr);
            if cuts {
                writeln!(self.text, "(declare-const r{i} {BV})").unwrap();
            }
            let state = if !cuts {
                expr.clone()
            } else if matches!(op, 35 | 40..=42 | 46) {
                self.bind(format!("(bvand r{i} {ONE})"))
            } else {
                format!("r{i}")
            };
            vars.push(state.clone());
            steps.push(Step { expr, fail, state });
        }
        steps
    }

    fn machine(&mut self, bytes: &[u8], n: usize, m: usize, steps: &[Step]) -> R<Vec<String>> {
        let bad = |_: wasmparser::BinaryReaderError| (33, 0);
        Validator::new().validate_all(bytes).map_err(bad)?;
        let mut first = None;
        let mut exported = false;
        for item in Parser::new(0).parse_all(bytes) {
            match item.map_err(bad)? {
                Payload::ImportSection(_) | Payload::StartSection { .. } => return Err((33, 0)),
                Payload::ExportSection(list) => {
                    for item in list {
                        let e = item.map_err(bad)?;
                        if e.name == "0" && e.kind == wasmparser::ExternalKind::Func && e.index == 0
                        {
                            exported = true
                        }
                    }
                }
                Payload::TypeSection(t) => {
                    let ty = t
                        .into_iter_err_on_gc_types()
                        .next()
                        .ok_or((33, 0))?
                        .map_err(bad)?;
                    if ty.params() != vec![ValType::I64; n]
                        || ty.results() != vec![ValType::I64; m + 1]
                    {
                        return Err((33, 0));
                    }
                }
                Payload::FunctionSection(f) => {
                    if f.into_iter().next().ok_or((33, 0))?.map_err(bad)? != 0 {
                        return Err((33, 0));
                    }
                }
                Payload::CodeSectionEntry(body) if first.is_none() => first = Some(body),
                _ => (),
            }
        }
        if !exported {
            return Err((33, 0));
        }
        let body = first.ok_or((33, 0))?;
        let mut locals: Vec<_> = (0..n).map(|i| format!("p{i}")).collect();
        for item in body.get_locals_reader().map_err(bad)? {
            let (count, ty) = item.map_err(bad)?;
            if ty != ValType::I64 || count > 32769 {
                return Err((33, 0));
            }
            locals.resize(locals.len() + count as usize, ZERO.into());
        }
        let mut stack: Vec<String> = vec![];
        let mut ops = body.get_operators_reader().map_err(bad)?;
        if !matches!(
            ops.read().map_err(bad)?,
            Block {
                blockty: BlockType::Empty
            }
        ) {
            return Err((33, 0));
        }
        if locals.len() != n + 1 + steps.len() {
            return Err((33, 0));
        }
        let mut i = 0;
        let mut status = None;
        let mut branch = None;
        let mut result = None;
        loop {
            let at = (33, ops.original_position() as usize);
            let op = ops.read().map_err(bad)?;
            macro_rules! pop {
                () => {
                    stack.pop().ok_or(at)?
                };
            }
            let dst = n + 1 + i;
            match op {
                LocalSet { local_index } | LocalTee { local_index } => {
                    let val = if matches!(op, LocalTee { .. }) {
                        stack.last().ok_or(at)?.clone()
                    } else {
                        pop!()
                    };
                    match local_index as usize {
                        k if k == n && i < steps.len() && status.is_none() && branch.is_none() => {
                            status = Some(val)
                        }
                        k if k == dst && result.is_none() && i < steps.len() => result = Some(val),
                        _ => return Err(at),
                    }
                }
                BrIf { relative_depth: 0 }
                    if i < steps.len() && branch.is_none() && status.is_some() =>
                {
                    let c = pop!();
                    branch = Some(format!("(distinct {c} {ZERO})"));
                }
                _ => {
                    let expr = match op {
                        Return => break,
                        I64Const { value } => constant(value as u64),
                        LocalGet { local_index }
                            if (local_index as usize) < dst && local_index as usize != n =>
                        {
                            locals[local_index as usize].clone()
                        }
                        I64Eqz => flag(format!("(= {} {ZERO})", pop!())),
                        I64ExtendI32U | I32WrapI64 => {
                            format!("(bvand {} #x00000000ffffffff)", pop!())
                        }
                        Select => {
                            let c = pop!();
                            let b = pop!();
                            let a = pop!();
                            format!("(ite (= {c} {ZERO}) {b} {a})")
                        }
                        _ => {
                            let b = pop!();
                            let a = pop!();
                            if matches!(op, I64DivU | I64RemU) {
                                self.bad.push(format!(
                                    "(and (not {}) (= {b} {ZERO}))",
                                    branch.as_deref().unwrap_or("false")
                                ));
                            }
                            match op {
                                I64Add => format!("(bvadd {a} {b})"),
                                I64Sub => format!("(bvsub {a} {b})"),
                                I64Mul => format!("(bvmul {a} {b})"),
                                I64DivU => format!("(bvudiv {a} {b})"),
                                I64RemU => format!("(bvurem {a} {b})"),
                                I64And => format!("(bvand {a} {b})"),
                                I64Or => format!("(bvor {a} {b})"),
                                I64Xor => format!("(bvxor {a} {b})"),
                                I64Eq => flag(format!("(= {a} {b})")),
                                I64LtU => flag(format!("(bvult {a} {b})")),
                                I64GtU => flag(format!("(bvugt {a} {b})")),
                                I64GeU => flag(format!("(bvuge {a} {b})")),
                                _ => return Err(at),
                            }
                        }
                    };
                    stack.push(self.bind(expr));
                }
            }
            if stack.is_empty()
                && let Some(value) = result.take()
            {
                let step = &steps[i];
                let actual = branch.take().unwrap_or_else(|| "false".into());
                let code = status.take().unwrap_or_else(|| ZERO.into());
                self.bad.push(format!("(or (xor {actual} {}) (and {actual} (distinct {code} {})) (and (not {actual}) (distinct {value} {})))",step.fail,constant(i as u64+1),step.expr));
                locals[dst] = step.state.clone();
                i += 1;
            }
        }
        if i != steps.len()
            || stack.len() != m + 1
            || !matches!(ops.read().map_err(bad)?, End)
            || !matches!(ops.read().map_err(bad)?,LocalGet{local_index} if local_index==n as u32)
        {
            return Err((33, 0));
        }
        for _ in 0..m {
            if !matches!(ops.read().map_err(bad)?, I64Const { value: 0 }) {
                return Err((33, 0));
            }
        }
        if !matches!(ops.read().map_err(bad)?, End) || !ops.eof() {
            return Err((33, 0));
        }
        Ok(stack)
    }
}

impl Plan {
    pub fn comparison(&self, other: &Plan) -> R<String> {
        if self.effects() != 0 || other.effects() != 0 {
            return Err((26, 0));
        }
        if self.arity() != other.arity() {
            return Err((25, other.arity()));
        }
        if self
            .graph
            .roots
            .iter()
            .map(|r| r[0])
            .ne(other.graph.roots.iter().map(|r| r[0]))
        {
            return Err((3, 0));
        }
        if self.graph.code.len() + other.graph.code.len() > 1024 || self.graph.roots.len() > 64 {
            return Err((4, 0));
        }
        let mut q = Query::new(self.arity());
        let a = q.source(self, false);
        let b = q.source(other, false);
        for (id, steps) in [a.as_slice(), b.as_slice()].iter().enumerate() {
            let guards = steps
                .iter()
                .filter(|s| s.fail != "false")
                .map(|s| s.fail.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            writeln!(q.text, "(define-fun f{id} () Bool (or false {guards}))").unwrap();
        }
        q.bad.push("(xor f0 f1)".into());
        for (left, right) in self.graph.roots.iter().zip(&other.graph.roots) {
            q.bad.push(format!(
                "(and (not f0) (not f1) (distinct {} {}))",
                a[left[1]].expr, b[right[1]].expr
            ))
        }
        Ok(q.finish())
    }

    pub fn obligation(&self, bytes: &[u8]) -> R<String> {
        let n = self.arity() + self.reads().len();
        if self.graph.code.len() > 4096 || bytes.len() > 1 << 20 {
            return Err((4, 0));
        }
        if self.graph.roots.iter().any(|r| !matches!(r[0], 0 | 9)) {
            return Err((26, self.effects() as usize));
        }
        let mut q = Query::new(n);
        let source = q.source(self, true);
        let machine = q.machine(bytes, n, self.graph.roots.len(), &source)?;
        q.bad.push(format!("(distinct {} {ZERO})", machine[0]));
        for (&[_, i, _], b) in self.graph.roots.iter().zip(&machine[1..]) {
            let a = &source[i].state;
            q.bad.push(format!("(distinct {a} {b})"))
        }
        Ok(q.finish())
    }
}

impl Query {
    fn new(n: usize) -> Self {
        let mut q = Query {
            text: "(set-logic QF_BV)\n".into(),
            count: 0,
            bad: vec![],
        };
        for i in 0..n {
            writeln!(q.text, "(declare-const p{i} {BV})").unwrap()
        }
        q
    }
    fn finish(mut self) -> String {
        writeln!(
            self.text,
            "(assert (or {}))\n(check-sat)",
            self.bad.join(" ")
        )
        .unwrap();
        self.text
    }
}
