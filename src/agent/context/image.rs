use super::{Agent, Context, Plan, Program, R, Record, Retained, Value, calls, json};
use crate::{
    Op,
    daemon::{Daemon, Kind},
    graph::Graph,
};
use sha2::{Digest, Sha256};

const MAX: usize = 2048;
const SIZE: usize = 5 + MAX * 9 + 32;

impl Program {
    pub(super) fn image(&self) -> R<Vec<u8>> {
        let g = &self.plan.graph;
        let n = g.code.len();
        let &[[tag @ (0 | 9), root, 0]] = g.roots.as_slice() else {
            return Err((26, 0));
        };
        if !(1..=MAX).contains(&n) || root + 1 != n {
            return Err((4, n));
        }
        let mut out = Vec::with_capacity(37 + n * 3);
        out.extend([53, 1, tag as u8]);
        out.extend((n as u16).to_le_bytes());
        for &Op(op, a, b) in &g.code {
            match op {
                1 if a < 128 => out.push(128 + a as u8),
                1 => {
                    out.push(1);
                    out.extend(a.to_le_bytes())
                }
                10 => out.extend([10, a as u8]),
                32..=46 => {
                    out.push(op);
                    for i in [a, b.into()] {
                        if n <= 256 {
                            out.push(i as u8)
                        } else {
                            out.extend((i as u16).to_le_bytes())
                        }
                    }
                }
                _ => return Err((26, 0)),
            }
        }
        out.extend(Sha256::digest(&out));
        Ok(out)
    }

    pub(super) fn restore(d: &Daemon, data: &[u8]) -> R<Self> {
        let plan = d.build(Kind::Image, data, || Self::decode(data))?;
        Ok(Self {
            plan,
            examples: vec![],
        })
    }

    fn decode(data: &[u8]) -> R<Plan> {
        let [53, 1, tag @ (0 | 9), a, b, ..] = *data else {
            return Err((27, 0));
        };
        let n = u16::from_le_bytes([a, b]) as usize;
        if !(1..=MAX).contains(&n) || !(37 + n..=37 + 9 * n).contains(&data.len()) {
            return Err((4, n));
        }
        let (body, check) = data.split_at(data.len() - 32);
        if Sha256::digest(body)[..] != *check {
            return Err((31, 0));
        }
        let mut bytes = &body[5..];
        let mut used = [false; 256];
        let mut code = Vec::with_capacity(n);
        for i in 0..n {
            let fault = (23, i);
            let &op = bytes.split_off_first().ok_or(fault)?;
            code.push(match op {
                128.. => Op(1, (op - 128) as u64, 0),
                1 => {
                    let x =
                        u64::from_le_bytes(bytes.split_off(..8).ok_or(fault)?.try_into().unwrap());
                    if x < 128 {
                        return Err(fault);
                    }
                    Op(1, x, 0)
                }
                10 => {
                    let &slot = bytes.split_off_first().ok_or(fault)?;
                    if std::mem::replace(&mut used[slot as usize], true) {
                        return Err(fault);
                    }
                    Op(10, slot.into(), 0)
                }
                32..=46 => {
                    let mut index = || -> R<u16> {
                        Ok(if n <= 256 {
                            (*bytes.split_off_first().ok_or(fault)?).into()
                        } else {
                            u16::from_le_bytes(
                                bytes.split_off(..2).ok_or(fault)?.try_into().unwrap(),
                            )
                        })
                    };
                    Op(op, index()?.into(), index()?.into())
                }
                _ => return Err(fault),
            });
        }
        if !bytes.is_empty() {
            return Err((23, n));
        }
        let graph = Graph::checked(code, vec![[tag.into(), n - 1, 0]], &[], &[])?;
        Ok(Plan {
            checked: vec![],
            reads: vec![],
            pool: vec![],
            graph,
        })
    }

    pub(super) fn chunks(d: &Daemon, rows: &[Value]) -> R<Self> {
        let mut buf = vec![];
        for (i, v) in rows.iter().enumerate() {
            let s = v.as_str().ok_or((27, i))?;
            if s.is_empty() || s.len() > 64 || buf.len() + s.len() / 2 > SIZE {
                return Err((4, i));
            }
            buf.extend(hex::decode(s).map_err(|_| (27, i))?);
        }
        Self::restore(d, &buf)
    }
}

impl Context {
    fn program(&self, id: u32) -> R<&Program> {
        match &self.record(&json!(id))?.retained {
            Retained::Program(p) => Ok(p),
            _ => Err((36, 0)),
        }
    }
}

impl Agent {
    pub fn program_image(&self, id: u32) -> R<Vec<u8>> {
        let p = self.context.as_ref().ok_or((36, 0))?.program(id)?;
        self.session.daemon.touch(&p.plan);
        p.image()
    }

    pub fn load_program(&mut self, bytes: &[u8]) -> R<u32> {
        let program = Program::restore(&self.session.daemon, bytes)?;
        let ctx = self.context.get_or_insert_with(Default::default);
        let id = ctx.serial.checked_add(1).ok_or((4, 0))?;
        let (rows, retained) = calls::built(program, id)?;
        ctx.remember(Record::new(id, rows, retained));
        Ok(id)
    }

    pub fn program_batch(&self, id: u32, bytes: &[u8]) -> R<Vec<u8>> {
        let plan = &self.context.as_ref().ok_or((36, 0))?.program(id)?.plan;
        let n = plan.arity();
        if n == 0 || !bytes.len().is_multiple_of(n * 8) {
            return Err((25, 0));
        }
        let rows = bytes.len() / (n * 8);
        if rows > 65536 || rows * plan.graph.code.len() > 1 << 26 {
            return Err((4, rows));
        }
        let mut k = self.session.daemon.kernel(plan)?;
        let mut xs = vec![0; rows.min(64) * n];
        let mut ys = [0; 64];
        let mut out = Vec::with_capacity(rows * 8);
        for (j, group) in bytes.chunks(n * 512).enumerate() {
            let m = group.len() / 8;
            for (x, v) in xs.iter_mut().zip(group.as_chunks::<8>().0) {
                *x = u64::from_le_bytes(*v)
            }
            k.batch(&xs[..m], &mut ys[..m / n])
                .map_err(|(e, i)| (e, j * 64 + i))?;
            for y in &ys[..m / n] {
                out.extend(y.to_le_bytes())
            }
        }
        Ok(out)
    }
}
