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
