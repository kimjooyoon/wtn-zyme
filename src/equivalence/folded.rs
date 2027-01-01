use super::{BV, Write, constant, flag};
use crate::{Plan, checkpoint, compile, floor};

#[derive(Clone, Copy)]
enum Word {
    Arg(usize),
    Lit(u64),
    Temp(usize),
}

use Word::*;

impl Word {
    fn names(self) -> (String, String) {
        match self {
            Arg(i) => (format!("row[{i}]"), format!("p{i}")),
            Lit(n) => (format!("{n}u64"), constant(n)),
            Temp(i) => (format!("u{i}"), format!("u{i}")),
        }
    }
}

#[derive(Default)]
struct Code {
    rust: Vec<String>,
    model: String,
}

enum Op {
    And,
    Or,
    Sub,
    Eq,
    Lt,
    Le,
    Bit(u32),
    Field,
    When(Word),
}

use Op::*;

impl Code {
    fn op(&mut self, kind: Op, a: Word, b: Word) -> Word {
        let (x, s) = a.names();
        let (y, t) = b.names();
        let (rust, smt) = match kind {
            And => (format!("{x} & {y}"), format!("(bvand {s} {t})")),
            Or => (format!("{x} | {y}"), format!("(bvor {s} {t})")),
            Sub => (format!("{x}.wrapping_sub({y})"), format!("(bvsub {s} {t})")),
            Eq => (format!("({x} == {y}) as u64"), flag(format!("(= {s} {t})"))),
            Lt => (
                format!("({x} < {y}) as u64"),
                flag(format!("(bvult {s} {t})")),
            ),
            Le => (
                format!("({x} <= {y}) as u64"),
                flag(format!("(bvule {s} {t})")),
            ),
            Bit(n) => {
                assert!(n < 64);
                (
                    format!("{x} | ({y} << {n})"),
                    format!("(bvor {s} (bvshl {t} {}))", constant(n.into())),
                )
            }
            Field => (
                format!("{x}.wrapping_shr(({y} << 2) as u32) & 15"),
                format!(
                    "(bvand (bvlshr {s} (bvshl (bvand {t} (_ bv15 64)) (_ bv2 64))) (_ bv15 64))"
                ),
            ),
            When(condition) => {
                let (z, u) = condition.names();
                (
                    format!("if {z} == 1 {{ {x} }} else {{ {y} }}"),
                    format!("(ite (= {u} (_ bv1 64)) {s} {t})"),
                )
            }
        };
        let i = self.rust.len();
        self.rust.push(rust);
        writeln!(self.model, "(define-fun u{i} () {BV} {smt})").unwrap();
        Temp(i)
    }

    fn all(&mut self, xs: &[Word]) -> Word {
        xs.iter()
            .copied()
            .reduce(|a, b| self.op(And, a, b))
            .unwrap()
    }

    fn successor(&mut self, start: usize) -> Word {
        let [h, r, nh, nr] = [0, 1, 2, 3].map(|i| Arg(start + i));
        let nonzero = self.op(Lt, Lit(1), nh);
        let release = self.op(Lt, Lit(0), nr);
        let dh = self.op(Sub, nh, h);
        let dr = self.op(Sub, nr, r);
        let a = self.op(Eq, dh, Lit(1));
        let b = self.op(Eq, dr, Lit(1));
        self.all(&[nonzero, release, a, b])
    }

    fn relative(&mut self, bound: u64) -> Word {
        let [t, i, e, c, elapsed] = [0, 1, 2, 3, 4].map(Arg);
        let from = self.op(Sub, i, t);
        let end = self.op(Sub, e, t);
        let at = self.op(Sub, c, t);
        let opened = self.op(Le, from, at);
        let live = self.op(Lt, at, end);
        let bounded = self.op(Le, end, Lit(bound));
        let valid = self.op(Lt, elapsed, end);
        let pass = self.all(&[opened, live, bounded, valid]);
        let overflow = self.op(Lt, Lit(u64::MAX - bound), t);
        self.op(When(overflow), Lit(2), pass)
    }

    fn lookup(&mut self, table: u64) -> Word {
        let [op, exists, exact, prev, state, parent] = [0, 1, 2, 3, 4, 5].map(Arg);
        let bits = [exists, exact, prev, state, parent]
            .into_iter()
            .reduce(|a, b| self.op(Or, a, b))
            .unwrap();
        let binary = self.op(Le, bits, Lit(1));
        let known = self.op(Le, op, Lit(2));
        let valid = self.op(And, binary, known);
        let next = self.successor(6);
        let linked = self.all(&[prev, state, parent, next]);
        let read = self.op(Eq, op, Lit(1));
        let hit = self.op(When(read), exact, linked);
        let slot = self.op(Bit(2), op, exists);
        let idx = self.op(Bit(3), slot, hit);
        let result = self.op(Field, Lit(table), idx);
        self.op(When(valid), result, Lit(0))
    }

    fn finish(
        mut self,
        name: &str,
        path: &str,
        bytes: &[u8],
        p: &Plan,
        result: Word,
    ) -> (String, String) {
        assert_eq!((p.effects(), p.reads().len()), (0, 0));
        assert!(matches!(p.graph.roots.as_slice(), [[0, _, 0]]));
        let (_, term) = result.names();
        let out = self.rust.pop().unwrap();
        assert_eq!(term, format!("u{}", self.rust.len()));
        let mut rust = format!(
            "#[rustfmt::skip]\nconst _: () = assert!(matches!({path}, {bytes:?}));\n\n#[inline]\npub fn {name}(row: &[u64; {}]) -> u64 {{\n",
            p.arity()
        );
        for (i, expr) in self.rust.iter().enumerate() {
            writeln!(rust, "    let u{i} = {expr};").unwrap();
        }
        writeln!(rust, "    {out}\n}}").unwrap();
        writeln!(self.model, "(define-fun folded () {BV} {term})").unwrap();
        (rust, self.model)
    }
}

fn value(plan: &Plan, row: &[u64]) -> u64 {
    let out = plan.eval_with(row, &[]).unwrap();
    assert_eq!((out.len(), out[0][0].as_u64()), (1, Some(0)));
    out[0][1].as_u64().unwrap()
}

fn limit(plan: &Plan) -> u64 {
    let (mut lo, mut hi) = (1, u64::MAX);
    while lo < hi {
        let mid = lo + (hi - lo).div_ceil(2);
        if value(plan, &[0, 0, mid, 0, 0]) == 1 {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    assert_eq!(value(plan, &[0, 0, lo, 0, 0]), 1);
    lo
}

fn table(plan: &Plan) -> u64 {
    let mut word = 0;
    for i in 0..16 {
        let hit = i >> 3;
        let state = value(plan, &[i & 3, (i >> 2) & 1, hit, hit, hit, hit, 1, 0, 2, 1]);
        assert!(state < 8);
        word |= state << (i * 4);
    }
    word
}

pub(super) fn advance() -> (String, String) {
    let bytes = checkpoint::ADVANCE;
    let plan = compile(bytes).unwrap();
    let mut code = Code::default();
    let out = code.successor(0);
    code.finish("advance", "super::ADVANCE", bytes, &plan, out)
}

pub(super) fn observe() -> (String, String) {
    let bytes = checkpoint::OBSERVE;
    let plan = compile(bytes).unwrap();
    let mut code = Code::default();
    let out = code.relative(limit(&plan));
    code.finish("observe", "super::OBSERVE", bytes, &plan, out)
}

pub(super) fn compare() -> (String, String) {
    let bytes = floor::COMPARE;
    let plan = compile(bytes).unwrap();
    let mut code = Code::default();
    let out = code.lookup(table(&plan));
    code.finish("compare", "crate::floor::COMPARE", bytes, &plan, out)
}

#[test]
fn emitted_folded_programs_are_current() {
    let rust = [advance().0, observe().0, compare().0].join("\n");
    if rust != include_str!("../checkpoint/folded.rs") {
        print!("BEGIN_FOLDED\n{rust}END_FOLDED\n");
        panic!("stale folded programs");
    }
}
