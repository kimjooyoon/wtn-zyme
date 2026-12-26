use crate::{Op, Plan, R, calc};

const LANES: usize = 64;
mod arm;

#[repr(align(128))]
struct Block([u64; LANES]);

#[derive(Clone, Copy)]
struct Inst {
    dst: u16,
    x: u16,
    y: u16,
    op: u8,
}

pub struct Kernel<'a> {
    plan: &'a Plan,
    code: Vec<Inst>,
    roots: Vec<u16>,
    linear: Option<(u64, u64)>,
    params: Vec<(u16, u8)>,
    regs: Vec<u64>,
    values: Vec<u64>,
    blocks: Vec<Block>,
}

pub(crate) struct Prepared {
    code: Vec<Inst>,
    roots: Vec<u16>,
    linear: Option<(u64, u64)>,
    params: Vec<(u16, u8)>,
    initial: Vec<u64>,
}

impl Plan {
    pub(crate) fn prepare(&self) -> R<Prepared> {
        let k = self.kernel()?;
        Ok(Prepared {
            code: k.code,
            roots: k.roots,
            linear: k.linear,
            params: k.params,
            initial: k.regs,
        })
    }
}
impl Prepared {
    pub(crate) fn bind<'a>(&self, plan: &'a Plan) -> Kernel<'a> {
        Kernel {
            plan,
            code: self.code.clone(),
            roots: self.roots.clone(),
            linear: self.linear,
            params: self.params.clone(),
            regs: self.initial.clone(),
            values: vec![0; plan.graph.roots.len()],
            blocks: vec![],
        }
    }
}

fn affine(p: &Plan) -> Option<(u64, u64)> {
    if p.arity() != 1
        || p.graph.code.len() < 2
        || p.graph.roots.len() != 1
        || p.graph.roots[0][0] != 0
        || p.graph
            .code
            .iter()
            .any(|op| !matches!(op.0, 1 | 10 | 32 | 34))
    {
        return None;
    }
    let n = p.graph.code.len();
    let mut stack = [(0u64, 0u64); 32];
    let mut heap;
    let forms = if n <= stack.len() {
        &mut stack[..n]
    } else {
        heap = vec![(0u64, 0u64); n];
        &mut heap[..]
    };
    for (i, &Op(op, x, y)) in p.graph.code.iter().enumerate() {
        let form = match op {
            1 => (0, x),
            10 => (1, 0),
            32 => {
                let (a, b) = forms[x as usize];
                let (c, d) = forms[y as usize];
                (a.checked_add(c)?, b.checked_add(d)?)
            }
            34 => {
                let (a, b, k) = match (forms[x as usize], forms[y as usize]) {
                    ((a, b), (0, k)) | ((0, k), (a, b)) if k > 0 => (a, b, k),
                    _ => return None,
                };
                (a.checked_mul(k)?, b.checked_mul(k)?)
            }
            _ => return None,
        };
        forms[i] = form;
    }
    Some(forms[p.graph.roots[0][1]])
}

fn layout(p: &Plan) -> (Vec<u16>, usize) {
    let nodes = &p.graph.code;
    let n = nodes.len();
    let mut last = vec![0u32; n];
    let mut slots = vec![0u16; n];
    let mut count = 0;
    for (i, &Op(op, x, y)) in nodes.iter().enumerate() {
        if op < 32 {
            slots[i] = count as u16;
            count += 1;
        } else {
            last[x as usize] = i as u32;
            last[y as usize] = i as u32;
        }
    }
    for root in &p.graph.roots {
        last[root[1]] = n as u32
    }
    let fixed = count;
    let mut free = Vec::new();
    for (i, &Op(op, x, y)) in nodes.iter().enumerate() {
        if op < 32 {
            continue;
        }
        slots[i] = free.pop().unwrap_or_else(|| {
            let slot = count as u16;
            count += 1;
            slot
        });
        let mut retire = |k: usize| {
            if slots[k] as usize >= fixed && last[k] == i as u32 {
                free.push(slots[k]);
            }
        };
        retire(x as usize);
        if x != u64::from(y) {
            retire(y as usize);
        }
    }
    (slots, count)
}

impl Plan {
    pub(crate) fn positive_affine(&self) -> bool {
        let g = &self.graph;
        let positive = |i: usize| matches!(g.code[i], Op(1, 1.., 0));
        self.arity() == 1
            && matches!(g.roots.as_slice(), [[0, _, 0]])
            && g.code.iter().all(|&Op(op, x, y)| match op {
                1 | 10 | 32 => true,
                34 => positive(x as usize) || positive(y as usize),
                _ => false,
            })
    }

    pub fn kernel(&self) -> R<Kernel<'_>> {
        if self.effects() != 0 || self.graph.roots.iter().any(|r| !matches!(r[0], 0 | 9)) {
            return Err((26, 0));
        }
        let n = self.graph.code.len();
        if n > 65536 {
            return Err((4, 65536));
        }
        let mut k = Kernel {
            plan: self,
            code: vec![],
            params: vec![],
            regs: vec![],
            blocks: vec![],
            roots: vec![],
            values: vec![0; self.graph.roots.len()],
            linear: affine(self),
        };
        if k.linear.is_some() {
            return Ok(k);
        }
        let (slots, count) = if n >= 32 { layout(self) } else { (vec![], n) };
        let slot = |i: usize| if slots.is_empty() { i as u16 } else { slots[i] };
        k.code
            .reserve_exact(self.graph.code.iter().filter(|op| op.0 >= 32).count());
        k.params.reserve_exact(self.arity());
        k.regs.resize(count, 0);
        k.roots = self.graph.roots.iter().map(|r| slot(r[1])).collect();
        for (id, &Op(op, a, b)) in self.graph.code.iter().enumerate() {
            let dst = slot(id);
            match op {
                1 => k.regs[dst as usize] = a,
                10 => k.params.push((dst, a as u8)),
                _ => k.code.push(Inst {
                    dst,
                    x: slot(a as usize),
                    y: slot(b as usize),
                    op,
                }),
            }
        }
        Ok(k)
    }
}

impl Kernel<'_> {
    pub fn check_events(&self, count: usize) -> R<()> {
        if self.width() != 4 {
            return Err((26, self.width()));
        }
        let graph = &self.plan.graph;
        if !(1..=crate::book::MAX_EVENTS).contains(&count)
            || graph.code.len() + graph.roots.len() > (1 << 22) / count
        {
            return Err((4, count));
        }
        if let Some(i) = graph.roots.iter().position(|r| r[0] != 0) {
            return Err((26, i));
        }
        Ok(())
    }
    pub fn width(&self) -> usize {
        self.values.len()
    }

    #[inline]
    pub fn apply(&mut self, inputs: &[u64]) -> R<&[u64]> {
        if inputs.len() != self.plan.arity() {
            return Err((25, inputs.len()));
        }
        if let Some((a, b)) = self.linear {
            if let Some(z) = inputs[0].checked_mul(a).and_then(|v| v.checked_add(b)) {
                self.values[0] = z;
            } else {
                let mut regs = vec![];
                self.plan.compute(inputs, &[], &mut regs)?;
                self.values[0] = regs[self.plan.graph.roots[0][1]];
            }
            return Ok(&self.values);
        }
        for &(dst, arg) in &self.params {
            self.regs[dst as usize] = inputs[arg as usize]
        }
        for (j, &Inst { dst, x, y, op }) in self.code.iter().enumerate() {
            self.regs[dst as usize] = calc(op, self.regs[x as usize], self.regs[y as usize])
                .ok_or_else(|| {
                    let i = self
                        .plan
                        .graph
                        .code
                        .iter()
                        .enumerate()
                        .filter(|(_, op)| op.0 >= 32)
                        .nth(j)
                        .unwrap()
                        .0;
                    (7, i)
                })?;
        }
        if let &[i] = self.roots.as_slice() {
            let i = i as usize;
            return Ok(&self.regs[i..=i]);
        }
        for (out, &i) in self.values.iter_mut().zip(&self.roots) {
            *out = self.regs[i as usize];
        }
        Ok(&self.values)
    }

    fn block(&mut self, inputs: &[u64], outputs: &mut [u64]) -> bool {
        if self.blocks.is_empty() {
            self.blocks = self.regs.iter().map(|&v| Block([v; LANES])).collect();
        }
        let n = self.plan.arity();
        if n == 1 && self.params.len() == 1 {
            self.blocks[self.params[0].0 as usize]
                .0
                .copy_from_slice(inputs);
        } else if n == 2
            && let &[(l, a), (r, b)] = self.params.as_slice()
            && a != b
        {
            let (x, y) = if a == 0 { (l, r) } else { (r, l) };
            arm::split(inputs, &mut self.blocks, x as usize, y as usize);
        } else {
            for &(dst, slot) in &self.params {
                let col = &mut self.blocks[dst as usize].0;
                for (out, row) in col.iter_mut().zip(inputs.chunks_exact(n)) {
                    *out = row[slot as usize]
                }
            }
        }
        for &Inst { dst, x, y, op } in &self.code {
            let (prior, tail) = self.blocks.split_at_mut(dst as usize);
            let (out, high) = tail.split_first_mut().unwrap();
            let get = |index: u16| {
                if index < dst {
                    &prior[index as usize]
                } else {
                    &high[(index - dst - 1) as usize]
                }
            };
            let (x, y) = (get(x), get(y));
            macro_rules! dispatch{
                ($($id:literal),+)=>{match op {
                    32=>if !arm::checked::<true>(x,y,out) {return false},
                    33=>if !arm::checked::<false>(x,y,out) {return false},
                    $($id=>for i in 0..LANES{
                        let Some(v)=calc($id,x.0[i],y.0[i]) else {return false};
                        out.0[i]=v;
                    },)+
                    _=>unreachable!(),
                }};
            }
            dispatch!(34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46);
        }
        if let &[i] = self.roots.as_slice() {
            outputs.copy_from_slice(&self.blocks[i as usize].0);
        } else if let &[x, y] = self.roots.as_slice() {
            arm::merge(&self.blocks[x as usize], &self.blocks[y as usize], outputs);
        } else {
            for (j, &i) in self.roots.iter().enumerate() {
                for (row, v) in outputs
                    .chunks_exact_mut(self.width())
                    .zip(&self.blocks[i as usize].0)
                {
                    row[j] = *v
                }
            }
        }
        true
    }

    pub fn batch(&mut self, inputs: &[u64], outputs: &mut [u64]) -> R<()> {
        let n = self.plan.arity();
        let m = self.width();
        if n == 0
            || !inputs.len().is_multiple_of(n)
            || !outputs.len().is_multiple_of(m)
            || inputs.len() / n != outputs.len() / m
        {
            return Err((25, inputs.len()));
        }
        if let Some((1, b)) = self.linear
            && inputs.len() >= 8
        {
            return arm::add_constant(inputs, outputs, b);
        }
        if let Some((a, b)) = self.linear {
            for (i, (&x, y)) in inputs.iter().zip(outputs).enumerate() {
                *y = x
                    .checked_mul(a)
                    .and_then(|v| v.checked_add(b))
                    .ok_or((7, i))?;
            }
            return Ok(());
        }
        for (k, (args, out)) in inputs
            .chunks(n * LANES)
            .zip(outputs.chunks_mut(m * LANES))
            .enumerate()
        {
            if args.len() == n * LANES && self.block(args, out) {
                continue;
            }
            for (j, (arg, row)) in args
                .chunks_exact(n)
                .zip(out.chunks_exact_mut(m))
                .enumerate()
            {
                row.copy_from_slice(self.apply(arg).map_err(|(e, _)| (e, k * LANES + j))?);
            }
        }
        Ok(())
    }
}

impl Kernel<'_> {
    pub(crate) fn memory(&self) -> usize {
        self.code.capacity() * std::mem::size_of::<Inst>()
            + self.roots.capacity() * 2
            + self.params.capacity() * std::mem::size_of::<(u16, u8)>()
            + 8 * (self.regs.capacity() + self.values.capacity())
            + self.blocks.capacity() * std::mem::size_of::<Block>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compile;

    #[test]
    fn event_shape_matches_graph() {
        let mut src = vec![10, 0];
        for _ in 0..64 {
            src.extend([129, 44]);
        }
        src.extend([48, 128, 48, 128, 48, 128, 48]);
        let p = compile(&src).unwrap();
        let k = p.kernel().unwrap();
        let nodes = p.graph()[2].as_array().unwrap().len();
        let last = (1 << 22) / nodes;
        assert!(last < crate::book::MAX_EVENTS);
        assert_eq!(k.check_events(last), Ok(()));
        for n in [0, last + 1, crate::book::MAX_EVENTS + 1, usize::MAX] {
            assert_eq!(k.check_events(n), Err((4, n)));
        }
        for i in 0..4 {
            let mut code = vec![];
            for j in 0..4 {
                if i == j {
                    code.extend([128, 129, 40, 54]);
                } else {
                    code.extend([128, 48]);
                }
            }
            let p = compile(&code).unwrap();
            let graph = p.graph();
            let id = graph[3][i].as_u64().unwrap() as usize;
            assert_ne!(graph[2][id][2], 1);
            assert_eq!(p.kernel().unwrap().check_events(1), Err((26, i)));
        }
        let p = compile(&[128, 48]).unwrap();
        assert_eq!(p.kernel().unwrap().check_events(1), Err((26, 1)));
    }

    #[test]
    fn shared_values_survive_reuse_and_multiple_blocks() {
        assert_eq!(std::mem::size_of::<Op>(), 16);
        assert_eq!(std::mem::size_of::<Inst>(), 8);
        for depth in [28, 29, 30, 31, 32, 33, 4096] {
            let mut src = vec![10, 0, 10, 1, 44, 4, 48, 4];
            for _ in 0..depth {
                src.extend([129, 44]);
            }
            src.extend([4, 48, 44, 4, 4, 40, 54, 48]);
            let p = compile(&src).unwrap();
            let mut k = p.kernel().unwrap();
            assert_eq!(k.width(), 4);
            for n in [1, 63, 64, 65, 129, 256] {
                let input: Vec<_> = (0..n).flat_map(|i| [i * 17, 8]).collect();
                let mut output = vec![0; 4 * n as usize];
                k.batch(&input, &mut output).unwrap();
                for (x, out) in input
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .zip(output.as_chunks::<4>().0)
                {
                    let a = x[0].abs_diff(x[1]);
                    let b = (0..depth).fold(a, |v, _| v.abs_diff(1));
                    let expected = [a, b, 1, a.abs_diff(b)];
                    assert_eq!(*out, expected);
                    assert_eq!(k.apply(x).unwrap(), expected);
                }
            }
            if depth > 32 {
                assert!(k.blocks.len() <= 9);
            }
        }
    }

    #[test]
    fn fusion_preserves_exact_failures_and_does_not_hide_overflow() {
        let mut src = vec![10, 0];
        for _ in 0..23 {
            src.extend([129, 32]);
        }
        for (tail, pair) in [
            (vec![130, 34], Some((2, 46))),
            (vec![130, 5, 34], Some((2, 46))),
            (vec![4, 32], Some((2, 46))),
            (vec![4, 34], None),
            (vec![128, 34], None),
            ([4, 32].repeat(64), None),
            (vec![129, 33], None),
        ] {
            let p = compile(&[&src[..], &tail, &[48]].concat()).unwrap();
            let mut k = p.kernel().unwrap();
            assert_eq!(k.linear, pair);
            for v in [
                0,
                1,
                19,
                u64::MAX / 2 - 23,
                u64::MAX / 2 - 22,
                u64::MAX - 22,
                u64::MAX,
            ] {
                let got = k.apply(&[v]).map(|r| r[0]);
                assert_eq!(
                    got,
                    p.eval_with(&[v], &[]).map(|r| r[0][1].as_u64().unwrap())
                );
            }
            if pair.is_some() {
                for i in [0, 1, 63, 64, 65, 128] {
                    let mut args = [7; 129];
                    args[i] = u64::MAX;
                    let mut out = [123; 129];
                    assert_eq!(k.batch(&args, &mut out), Err((7, i)));
                    assert!(out[..i].iter().all(|x| *x == 60));
                    assert!(out[i..].iter().all(|x| *x == 123));
                }
                assert!(k.code.is_empty() && k.blocks.is_empty() && k.regs.is_empty());
            }
        }
    }

    #[test]
    fn fault_after_recycling_leaves_the_next_run_clean() {
        let mut src = vec![10, 0];
        for _ in 0..64 {
            src.extend([129, 44]);
        }
        src.extend([10, 1, 38, 48]);
        let p = compile(&src).unwrap();
        let mut k = p.kernel().unwrap();
        let mut xs = [201u64, 2].repeat(145);
        let mut ys = [0u64; 145];
        for i in [63, 64, 66, 143] {
            xs[2 * i + 1] = 0;
            assert_eq!(k.batch(&xs, &mut ys), Err((7, i)));
            assert_eq!(
                k.apply(&[201, 0]).unwrap_err(),
                p.eval_with(&[201, 0], &[]).unwrap_err()
            );
            xs[2 * i + 1] = 2;
            k.batch(&xs, &mut ys).unwrap();
            assert_eq!(ys, [68; 145]);
        }
    }
}
