use super::{Agent, Catalog};
use crate::{Op, Plan, R, graph::Graph, library::array};
use serde_json::{Value, json};

const LIMIT: usize = (1 << 24) - 1;
const HEADER: usize = 8;
const LANES: usize = 64;

pub(super) struct Job {
    plan: Plan,
    flags: u8,
    outputs: u8,
    reads: u8,
}

impl Job {
    pub(super) fn new(id: usize, mut plan: Plan, flags: &Value) -> R<Self> {
        let bad = (27, id);
        let reads = plan.reads.len();
        if id == 4 {
            if plan.reads != ["balance p"] || plan.arity() != 3 || plan.effects() != 1 {
                return Err(bad);
            }
            let mut code = plan.graph.code;
            let mut replaced = 0;
            for op in &mut code {
                if *op == Op(16, 0, 0) {
                    *op = Op(10, 3, 0);
                    replaced += 1;
                }
            }
            if replaced != 1 {
                return Err(bad);
            }
            plan.reads.clear();
            plan.graph = Graph::checked(code, plan.graph.roots, &[], &plan.pool)?;
        }
        let n = plan.arity();
        let m = plan.graph.roots.len();
        if !(1..=8).contains(&n)
            || !(1..=8).contains(&m)
            || plan.effects() != 0
            || (id == 3 && (n, m) != (4, 2))
            || (id == 4 && m != 5)
        {
            return Err(bad);
        }
        let mut bits = 0;
        for flag in array(flags, id)? {
            let i = flag.as_u64().filter(|&x| x < n as u64).ok_or(bad)?;
            bits |= 1u8 << i;
        }
        let mut outputs = 0;
        for (i, root) in plan.graph.roots.iter().enumerate() {
            match root[0] {
                0 => (),
                9 => outputs |= 1u8 << i,
                _ => return Err(bad),
            }
        }
        Ok(Self {
            plan,
            flags: bits,
            outputs,
            reads: reads as u8,
        })
    }

    fn rows(&self, data: &[u8]) -> R<Vec<u8>> {
        let n = self.plan.arity();
        let mut k = self.plan.kernel()?;
        let m = k.width();
        if !data.len().is_multiple_of(8 * n) {
            return Err((25, data.len() / (8 * n)));
        }
        let size = data.len() / (8 * n) * (8 * m);
        if size > LIMIT - HEADER {
            return Err((4, size));
        }
        let mut result = Vec::with_capacity(size);
        let mut inputs = [0u64; LANES * 8];
        let mut outputs = [0u64; LANES * 8];
        for (block, bytes) in data.chunks(LANES * 8 * n).enumerate() {
            let count = bytes.len() / (8 * n);
            let offset = block * LANES;
            let xs = &mut inputs[..count * n];
            for (x, b) in xs.iter_mut().zip(bytes.as_chunks::<8>().0) {
                *x = u64::from_le_bytes(*b);
            }
            if self.flags != 0 {
                for (i, row) in xs.chunks_exact(n).enumerate() {
                    let mut bits = self.flags;
                    while bits != 0 {
                        if row[bits.trailing_zeros() as usize] > 1 {
                            return Err((27, offset + i));
                        }
                        bits &= bits - 1;
                    }
                }
            }
            let ys = &mut outputs[..count * m];
            k.batch(xs, ys).map_err(|(e, j)| (e, offset + j))?;
            for x in ys {
                result.extend_from_slice(&x.to_le_bytes());
            }
        }
        Ok(result)
    }
}

enum Step<'a, const M: usize> {
    Native(fn(&[u64; 4]) -> Option<[u64; M]>),
    Checked(crate::Kernel<'a>),
}

impl<const M: usize> Step<'_, M> {
    #[inline]
    fn apply(&mut self, args: &[u64; 4], group: usize) -> R<[u64; M]> {
        match self {
            Self::Native(f) => f(args).ok_or((7, group)),
            Self::Checked(k) => k
                .apply(args)
                .map_err(|(e, _)| (e, group))?
                .try_into()
                .map_err(|_| (25, group)),
        }
    }
}

macro_rules! specialize {
    ($name:ident, $m:literal, [$(($op:literal, $a:literal, $b:literal)),+ $(,)?], [$(($tag:literal, $root:literal)),+ $(,)?]) => {
        fn $name(plan: &Plan) -> R<Step<'_, $m>> {
            const CODE: &[Op] = &[$(Op($op, $a, $b)),+];
            const ROOTS: &[[usize;3]] = &[$([$tag, $root, 0]),+];
            if plan.graph.code != CODE || plan.graph.roots != ROOTS {
                return Ok(Step::Checked(plan.kernel()?));
            }
            Ok(Step::Native(|xs| {
                let mut regs = [0u64; CODE.len()];
                let mut i = 0;
                $(
                    regs[i] = match $op {
                        1 => $a,
                        10 => *xs.get($a)?,
                        op => crate::calc(op, regs[$a], regs[$b])?,
                    };
                    i += 1;
                )+
                debug_assert_eq!(i, CODE.len());
                Some([$(regs[$root]),+])
            }))
        }
    };
}

specialize!(
    price_step,
    2,
    [
        (10, 0, 0),
        (10, 2, 0),
        (32, 0, 1),
        (10, 1, 0),
        (10, 3, 0),
        (1, 1, 0),
        (40, 4, 5),
        (1, 0, 0),
        (45, 6, 7),
        (40, 7, 7),
        (46, 6, 9),
        (45, 10, 1),
        (32, 8, 11),
        (32, 3, 12)
    ],
    [(0, 2), (0, 13)]
);
specialize!(
    spend_step,
    5,
    [
        (10, 3, 0),
        (10, 0, 0),
        (10, 1, 0),
        (32, 1, 2),
        (43, 3, 0),
        (35, 0, 1),
        (10, 2, 0),
        (33, 0, 6),
        (36, 7, 1),
        (45, 5, 8),
        (33, 1, 8),
        (45, 5, 10)
    ],
    [(0, 0), (0, 4), (9, 5), (0, 9), (0, 11)]
);

impl Catalog {
    pub(super) fn shape(&self) -> R<Value> {
        let mut rows = Vec::new();
        for (id, job) in self.jobs.iter().enumerate() {
            let key = self.bundles[id][1].as_str().ok_or((27, id))?;
            let digest = hex::decode(key).map_err(|_| (27, id))?;
            rows.push(json!([
                id,
                job.plan.arity(),
                job.plan.graph.roots.len(),
                job.flags,
                job.outputs,
                job.reads,
                digest
            ]));
        }
        Ok(json!([
            51,
            1,
            LIMIT,
            rows,
            [[67, 3], [68, 3, 4], [crate::book::tape::ID, 38]]
        ]))
    }

    fn groups(&self, quote: bool, mut data: &[u8]) -> R<Vec<u8>> {
        let mut price = price_step(&self.jobs.get(3).ok_or((28, 3))?.plan)?;
        let mut spend = if quote {
            Some(spend_step(&self.jobs.get(4).ok_or((28, 4))?.plan)?)
        } else {
            None
        };
        let mut result = Vec::new();
        let mut i = 0;
        while !data.is_empty() {
            let (len, rest) = data.split_first_chunk::<4>().ok_or((9, i))?;
            let count = u32::from_le_bytes(*len) as usize;
            let (amounts, items) = rest
                .split_at_checked(if quote { 16 } else { 0 })
                .ok_or((9, i))?;
            if count > items.len() / 9 {
                return Err((9, i));
            }
            let (batch, tail) = items.split_at(count * 9);
            data = tail;
            let size = result.len() + if quote { 56 } else { 16 };
            if size > LIMIT - HEADER {
                return Err((4, size));
            }
            let mut args = [0; 4];
            for pair in batch.as_chunks::<9>().0 {
                let (flag, amount) = pair.split_last().unwrap();
                if *flag > 1 {
                    return Err((27, i));
                }
                args[2] = u64::from_le_bytes(amount.try_into().unwrap());
                args[3] = *flag as u64;
                let out = price.apply(&args, i)?;
                args[..2].copy_from_slice(&out);
            }
            result.extend_from_slice(&args[0].to_le_bytes());
            result.extend_from_slice(&args[1].to_le_bytes());
            if let Some(k) = &mut spend {
                for (dst, word) in args[2..].iter_mut().zip(amounts.as_chunks::<8>().0) {
                    *dst = u64::from_le_bytes(*word);
                }
                for x in k.apply(&args, i)? {
                    result.extend_from_slice(&x.to_le_bytes());
                }
            }
            i += 1;
        }
        Ok(result)
    }
}

impl Agent {
    pub fn packed(&self, id: u8, data: &[u8]) -> R<Vec<u8>> {
        if data.len() > LIMIT - HEADER {
            return Err((4, data.len()));
        }
        if id == crate::book::tape::ID {
            return crate::book::tape::Tape::parse(data)?.run();
        }
        let catalog = Catalog::get()?;
        match id {
            67 | 68 => catalog.groups(id == 68, data),
            _ => catalog
                .jobs
                .get(id as usize)
                .ok_or((28, id as usize))?
                .rows(data),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::Write,
        process::{Command, Stdio},
    };

    fn solve(query: String, answer: &[u8]) {
        let mut p = Command::new("z3")
            .args(["-T:15", "-in"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        p.stdin.take().unwrap().write_all(query.as_bytes()).unwrap();
        let result = p.wait_with_output().unwrap();
        assert!(result.status.success());
        assert_eq!(result.stdout, answer);
    }

    #[test]
    fn symbolic_price_and_snapshot() {
        let catalog = Catalog::get().unwrap();
        for id in [3, 4] {
            let source: Vec<u8> =
                serde_json::from_value(catalog.bundles[id][2][3].clone()).unwrap();
            let p = crate::compile(&source).unwrap();
            let projected = &catalog.jobs[id].plan;
            let machine = projected.wasm().unwrap();
            solve(p.obligation(&machine).unwrap(), b"unsat\n");
            if id == 3 {
                let mut src = [
                    10, 0, 10, 2, 32, 48, 10, 1, 10, 3, 129, 40, 128, 128, 40, 46, 10, 2, 45, 32,
                    48,
                ];
                solve(
                    p.comparison(&crate::compile(&src).unwrap()).unwrap(),
                    b"unsat\n",
                );
                src[10] = 128;
                solve(
                    p.comparison(&crate::compile(&src).unwrap()).unwrap(),
                    b"sat\n",
                );
            }
        }
    }

    fn compare<const M: usize>(mut step: Step<'_, M>, p: &Plan) {
        assert!(matches!(step, Step::Native(_)));
        let mut fallback = Step::Checked(p.kernel().unwrap());
        let numbers = [
            0,
            1,
            2,
            20,
            255,
            65536,
            u64::MAX / 2,
            u64::MAX - 1,
            u64::MAX,
        ];
        for x in numbers {
            for y in numbers {
                for z in numbers {
                    for w in numbers {
                        let args = [x, y, z, w];
                        assert_eq!(step.apply(&args, 7), fallback.apply(&args, 7));
                    }
                }
            }
        }
    }

    #[test]
    fn specialization_guard_and_faults() {
        let c = Catalog::get().unwrap();
        let p = &c.jobs[3].plan;
        let q = &c.jobs[4].plan;
        compare(price_step(p).unwrap(), p);
        compare(spend_step(q).unwrap(), q);
        let other = crate::compile(&[10, 0, 10, 2, 32, 48, 10, 1, 10, 3, 32, 48]).unwrap();
        let mut generic = price_step(&other).unwrap();
        assert!(matches!(generic, Step::Checked(_)));
        assert_eq!(generic.apply(&[1, 2, 3, 4], 0), Ok([4, 6]));
    }
}
