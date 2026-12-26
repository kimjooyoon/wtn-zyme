use crate::{Op, Plan, R, calc};

const LANES: usize = 64;
type Block = [u64; LANES];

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
    params: Vec<(u16, u8)>,
    regs: Vec<u64>,
    values: Vec<u64>,
    blocks: Vec<Block>,
}

impl Plan {
    pub fn kernel(&self) -> R<Kernel<'_>> {
        if self.effects() != 0 || self.graph.roots.iter().any(|r| !matches!(r[0], 0 | 9)) {
            return Err((26, 0));
        }
        let mut code = Vec::with_capacity(self.graph.code.len());
        let mut params = Vec::with_capacity(self.arity());
        let mut regs = vec![0; self.graph.code.len()];
        for (id, &Op(op, a, b)) in self.graph.code.iter().enumerate() {
            let dst = u16::try_from(id).map_err(|_| (4, id))?;
            match op {
                1 => regs[id] = a,
                10 => params.push((dst, a as u8)),
                _ => code.push(Inst {
                    dst,
                    x: a as u16,
                    y: b as u16,
                    op,
                }),
            }
        }
        Ok(Kernel {
            plan: self,
            code,
            params,
            regs,
            values: vec![0; self.graph.roots.len()],
            blocks: vec![],
        })
    }
}

impl Kernel<'_> {
    pub fn width(&self) -> usize {
        self.values.len()
    }

    #[inline]
    pub fn apply(&mut self, inputs: &[u64]) -> R<&[u64]> {
        if inputs.len() != self.plan.arity() {
            return Err((25, inputs.len()));
        }
        for &(dst, arg) in &self.params {
            self.regs[dst as usize] = inputs[arg as usize]
        }
        for &Inst { dst, x, y, op } in &self.code {
            self.regs[dst as usize] =
                calc(op, self.regs[x as usize], self.regs[y as usize]).ok_or((7, dst as usize))?;
        }
        if let [[_, i, _]] = self.plan.graph.roots.as_slice() {
            return Ok(&self.regs[*i..=*i]);
        }
        for (out, &[_, i, _]) in self.values.iter_mut().zip(&self.plan.graph.roots) {
            *out = self.regs[i];
        }
        Ok(&self.values)
    }

    fn block(&mut self, inputs: &[u64], outputs: &mut [u64]) -> bool {
        if self.blocks.is_empty() {
            self.blocks = self.regs.iter().map(|&v| [v; LANES]).collect();
        }
        let n = self.plan.arity();
        if n == 1 {
            self.blocks[self.params[0].0 as usize].copy_from_slice(inputs);
        } else {
            for &(dst, slot) in &self.params {
                let col = &mut self.blocks[dst as usize];
                for (out, row) in col.iter_mut().zip(inputs.chunks_exact(n)) {
                    *out = row[slot as usize]
                }
            }
        }
        for &Inst { dst, x, y, op } in &self.code {
            let (prior, tail) = self.blocks.split_at_mut(dst as usize);
            let out = &mut tail[0];
            let (x, y) = (&prior[x as usize], &prior[y as usize]);
            macro_rules! dispatch{
                ($($id:literal),+)=>{match op {
                    $($id=>for i in 0..LANES{
                        let Some(v)=calc($id,x[i],y[i]) else {return false};
                        out[i]=v;
                    },)+
                    _=>unreachable!(),
                }};
            }
            dispatch!(32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46);
        }
        if let [[_, i, _]] = self.plan.graph.roots.as_slice() {
            outputs.copy_from_slice(&self.blocks[*i]);
        } else {
            for (j, &[_, i, _]) in self.plan.graph.roots.iter().enumerate() {
                for (row, v) in outputs.chunks_exact_mut(self.width()).zip(&self.blocks[i]) {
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
            + self.params.capacity() * std::mem::size_of::<(u16, u8)>()
            + 8 * (self.regs.capacity() + self.values.capacity())
            + self.blocks.capacity() * std::mem::size_of::<Block>()
    }
}
