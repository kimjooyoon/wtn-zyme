impl Builder {
    fn node(&mut self, op: Op) -> usize {
        *self.ids.entry(op).or_insert_with(|| {
            self.code.push(op);
            self.code.len() - 1
        })
    }
    fn lit(&mut self, x: u64) {
        let i = self.node(Op(1, x, 0));
        self.stack.push(N(i))
    }
    fn expand(&mut self, src: &[u8], depth: usize, origin: usize) -> R<()> {
        if self.work > 1 << 20 || depth > 32 {
            return Err((4, origin));
        }
        let mut pc = 0;
        while pc < src.len() {
            let at = if depth == 0 { pc } else { origin };
            let op = src[pc];
            pc += 1;
            let mut take = |n: usize| {
                let s = src.get(pc..pc + n).ok_or((1, at))?;
                pc += n;
                Ok(s)
            };
            self.work += 1;
            if self.work > 1 << 20
                || self.code.len() >= LIMIT
                || self.stack.len() >= 4096
                || self.outputs.len() >= 4096
            {
                return Err((4, at));
            }
            macro_rules! pop {
                () => {
                    self.stack.pop().ok_or((2, at))?
                };
                ($t:ident) => {
                    match pop!() {
                        $t(x) => x,
                        _ => return Err((3, at)),
                    }
                };
            }
            match op {
                1 => self.lit(u64::from_le_bytes(take(8)?.try_into().unwrap())),
                2 => {
                    let n = take(1)?[0] as usize;
                    let s = std::str::from_utf8(take(n)?).map_err(|_| (5, at))?;
                    if !symbol(s) {
                        return Err((5, at));
                    }
                    self.stack.push(S(s.into()));
                    self.work += n;
                }
                3 => {
                    let n = u16::from_le_bytes(take(2)?.try_into().unwrap()) as usize;
                    self.stack.push(Q(take(n)?.into()));
                    self.work += n;
                }
                4 => {
                    let a = self.stack.last().ok_or((2, at))?.clone();
                    self.stack.push(a)
                }
                5 => {
                    let b = pop!();
                    let a = pop!();
                    self.stack.extend([b, a])
                }
                6 => {
                    pop!();
                }
                7 => {
                    let q = pop!(Q);
                    self.expand(&q, depth + 1, at)?;
                }
                8 => {
                    let b = pop!(Q);
                    let a = pop!(Q);
                    let n = a.len() + b.len();
                    self.work += n;
                    if n > LIMIT {
                        return Err((4, at));
                    }
                    self.stack.push(Q([&*a, &*b].concat().into()))
                }
                9 => {
                    let q = pop!(Q);
                    let i = pop!(N);
                    let Op(1, n, _) = self.code[i] else {
                        return Err((6, at));
                    };
                    if n > 4096 {
                        return Err((4, at));
                    }
                    for _ in 0..n {
                        self.work += 1;
                        self.expand(&q, depth + 1, at)?;
                    }
                }
                10 => {
                    let slot = take(1)?[0];
                    let i = self.node(Op(10, slot as u64, 0));
                    self.stack.push(N(i));
                }
                11 => {
                    let depth = u16::from_le_bytes(take(2)?.try_into().unwrap()) as usize;
                    let i = self.stack.len().checked_sub(depth + 1).ok_or((2, at))?;
                    self.stack.push(self.stack[i].clone());
                }
                16..=18 => {
                    let line = match op {
                        16 => format!("balance {}", pop!(S)),
                        17 => format!("offers {}", pop!(S)),
                        _ => "phase_totals".into(),
                    };
                    if self.reads.len() >= 4096 && !self.queries.contains_key(&line) {
                        return Err((4, at));
                    }
                    let k = *self.queries.entry(line.clone()).or_insert_with(|| {
                        self.reads.push(line);
                        self.reads.len() - 1
                    });
                    let i = self.node(Op(op, k as u64, 0));
                    self.stack.push(N(i))
                }
                32..=46 => {
                    let [l, r, t] = signature(op).ok_or((0, at))?;
                    let b = if r == 4 { pop!(B) } else { pop!(N) };
                    let a = if l == 4 { pop!(B) } else { pop!(N) };
                    if let (Op(1, x, _), Op(1, y, _)) = (self.code[a], self.code[b])
                        && t == 1
                    {
                        self.lit(calc(op, x, y).ok_or((7, at))?)
                    } else {
                        let i = self.node(Op(op, a as u64, u32::try_from(b).map_err(|_| (4, b))?));
                        self.stack.push(if t == 4 { B(i) } else { N(i) })
                    }
                }
                54 => {
                    let i = pop!(B);
                    self.outputs.push([9, i, 0])
                }
                48 => {
                    let i = pop!(N);
                    self.outputs.push([0, i, 0])
                }
                49 => {
                    let f = pop!(Q);
                    let t = pop!(Q);
                    let i = pop!(B);
                    self.work += t.len() + f.len();
                    if self.work > 1 << 20 {
                        return Err((4, at));
                    }
                    self.outputs.push([1, i, self.pool.len()]);
                    self.pool.extend([t.to_vec(), f.to_vec()]);
                }
                64..=66 => {
                    let policy = if op == 66 {
                        let q = pop!(Q);
                        check_policy(&q, at)?;
                        q.to_vec()
                    } else {
                        vec![]
                    };
                    let i = pop!(N);
                    let who = pop!(S);
                    let name = if op == 65 {
                        pop!(S).as_bytes().to_vec()
                    } else {
                        policy
                    };
                    self.work += who.len() + name.len();
                    self.outputs.push([(op - 60) as usize, i, self.pool.len()]);
                    self.pool.push(who.as_bytes().to_vec());
                    if op != 64 {
                        self.pool.push(name)
                    }
                }
                50..=53 => {
                    let q = pop!(Q);
                    let sink = if op == 53 {
                        [8, pop!(N), self.pool.len()]
                    } else if op == 52 {
                        check_policy(&q, at)?;
                        [7, pop!(N), self.pool.len()]
                    } else if op == 51 {
                        [3, pop!(N), self.pool.len()]
                    } else {
                        [2, 0, self.pool.len()]
                    };
                    self.work += q.len();
                    if self.work > 1 << 20 {
                        return Err((4, at));
                    }
                    self.outputs.push(sink);
                    self.pool.push(q.to_vec())
                }
                128..=255 => self.lit((op - 128) as u64),
                _ => return Err((0, at)),
            }
        }
        Ok(())
    }
}
fn signature(op: u8) -> Option<[u8; 3]> {
    match op {
        32..=34 | 36..=39 | 43 | 44 => Some([1, 1, 1]),
        35 | 40 => Some([1, 1, 4]),
        41 | 42 | 46 => Some([4, 4, 4]),
        45 => Some([4, 1, 1]),
        _ => None,
    }
}
#[inline]
fn calc(op: u8, x: u64, y: u64) -> Option<u64> {
    match op {
        32 => x.checked_add(y),
        33 => x.checked_sub(y),
        34 => x.checked_mul(y),
        35 => Some((x >= y) as u64),
        36 => Some(x.min(y)),
        37 => Some(x.max(y)),
        38 => x.checked_div(y),
        39 => x.checked_rem(y),
        40 => Some((x == y) as u64),
        41 => Some(x & y),
        42 => Some(x | y),
        43 => Some(x.saturating_sub(y)),
        44 => Some(x.abs_diff(y)),
        45 => Some(if x == 1 { y } else { 0 }),
        46 => Some(x ^ y),
        _ => None,
    }
}
pub fn compile(src: &[u8]) -> R<Plan> {
    let mut fuel = 1 << 20;
    build(src, &mut fuel)
}
fn build(src: &[u8], fuel: &mut usize) -> R<Plan> {
    if src.len() > LIMIT {
        return Err((4, LIMIT));
    }
    let mut b = Builder::default();
    b.expand(src, 0, 0)?;
    *fuel = fuel.checked_sub(b.work).ok_or((4, src.len()))?;
    if !b.stack.is_empty() || b.outputs.is_empty() {
        return Err((8, src.len()));
    }
    drop(b.ids);
    drop(b.queries);
    drop(b.stack);
    let mut live = vec![false; b.code.len()];
    for &[tag, id, _] in &b.outputs {
        if tag != 2 {
            live[id] = true
        }
    }
    for (i, &Op(op, a, c)) in b.code.iter().enumerate().rev() {
        if live[i] && op >= 32 {
            live[a as usize] = true;
            live[c as usize] = true;
        }
    }
    let mut remap = vec![0u32; b.code.len()];
    let mut reads = Vec::new();
    let mut code = b.code;
    let mut dst = 0;
    for i in 0..code.len() {
        if !live[i] {
            continue;
        }
        remap[i] = u32::try_from(dst).map_err(|_| (4, i))?;
        let Op(op, a, c) = code[i];
        code[dst] = match op {
            16..=18 => {
                reads.push(std::mem::take(&mut b.reads[a as usize]));
                Op(op, reads.len() as u64 - 1, 0)
            }
            32..=46 => Op(op, remap[a as usize] as u64, remap[c as usize]),
            _ => code[i],
        };
        dst += 1;
    }
    code.truncate(dst);
    if code.capacity() > dst.saturating_add(dst / 4) {
        code.shrink_to_fit()
    }
    drop(live);
    drop(b.reads);
    for [tag, id, _] in &mut b.outputs {
        if *tag != 2 {
            *id = remap[*id] as usize
        }
    }
    drop(remap);
    Ok(Plan {
        checked: (0..b.pool.len()).map(|_| OnceLock::new()).collect(),
        graph: graph::Graph::checked(code, b.outputs, &reads, &b.pool)?,
        reads,
        pool: b.pool,
    })
}
