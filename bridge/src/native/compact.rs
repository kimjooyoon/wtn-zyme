use super::*;
use std::{
    collections::BTreeMap,
    fmt::Write as _,
    io::{Read, Write},
};
use wtn_zyme::{book::MAX_EVENTS, compile};
fn read<const N: usize>(input: &mut impl Read, index: usize) -> R<[u8; N]> {
    let mut bytes = [0; N];
    input.read_exact(&mut bytes).map_err(|_| (9, index))?;
    Ok(bytes)
}
fn end(input: &mut impl BufRead) -> R<()> {
    if input.fill_buf().map_err(|_| (11, 0))?.is_empty() {
        Ok(())
    } else {
        Err((13, 0))
    }
}
fn count(input: &mut impl Read) -> R<usize> {
    let n = u32::from_le_bytes(read(input, 0)?) as usize;
    if !(1..=MAX_EVENTS).contains(&n) {
        return Err((4, n));
    }
    Ok(n)
}
impl Host {
    pub fn balances(
        &mut self,
        project: bool,
        mut input: impl BufRead,
        mut out: impl Write,
    ) -> R<()> {
        let n = count(&mut input)?;
        let mut ids = vec![0; n * 2];
        input.read_exact(&mut ids).map_err(|_| (9, 0))?;
        end(&mut input)?;
        let (guard, _) = self.lock(false)?;
        let send = |rev: &str, lookup: &dyn Fn(u16) -> [u64; 2]| -> R<()> {
            drop(guard);
            out.write_all(&revision(rev)?).map_err(|_| (11, 0))?;
            for (i, id) in ids.as_chunks::<2>().0.iter().enumerate() {
                for x in lookup(u16::from_le_bytes(*id)) {
                    out.write_all(&x.to_le_bytes()).map_err(|_| (11, i))?
                }
            }
            out.flush().map_err(|_| (11, n))
        };
        if project && let Ok((doc, rev)) = projection::store(&self.file).read_versioned() {
            return send(&rev, &|id| doc.book.balance(id));
        }
        let (doc, version) = self.store.read_versioned().map_err(|_| (10, 0))?;
        send(&version, &|id| {
            let p = purse(doc, id as u64);
            [p.free, p.earned]
        })
    }
    pub fn block(&mut self, project: bool, mut input: impl BufRead, mut out: impl Write) -> R<()> {
        let expected: Revision = read(&mut input, 0)?;
        let n = count(&mut input)?;
        if n as u64 > self.scope.writes {
            return Err((18, 0));
        }
        let size = u16::from_le_bytes(read(&mut input, 0)?) as usize;
        let mut code = vec![0; size];
        input.read_exact(&mut code).map_err(|_| (9, 0))?;
        let plan = compile(&code)?;
        let mut kernel = plan.kernel()?;
        let width = plan.arity();
        if kernel.width() != 4 || width > 64 || width * n > 1 << 20 {
            return Err((26, 0));
        }
        let graph = plan.graph();
        if graph[2].as_array().unwrap().len() * n > 1 << 22 {
            return Err((4, n));
        }
        for (i, id) in graph[3].as_array().unwrap().iter().enumerate() {
            if graph[2][id.as_u64().unwrap() as usize][2] != 1 {
                return Err((26, i));
            }
        }
        let mut args = [0; 64];
        let mut row = [0; 512];
        let mut total = 0;
        let mut offered = BTreeMap::new();
        let mut statements = String::with_capacity(n * 16);
        for i in 0..n {
            let buf = &mut row[..8 * width];
            input.read_exact(buf).map_err(|_| (9, i))?;
            for (arg, chunk) in args.iter_mut().zip(buf.as_chunks::<8>().0) {
                *arg = u64::from_le_bytes(*chunk)
            }
            let event: Event = kernel
                .apply(&args[..width])
                .map_err(|(c, _)| (c, i))?
                .try_into()
                .map_err(|_| (26, i))?;
            let [op, a, b, q] = event;
            if !valid(event, false) || op < 2 {
                return Err((27, i));
            }
            self.scope.permit(event, 3, i)?;
            total += q;
            if total > self.scope.remaining {
                return Err((18, i));
            }
            match op {
                2 => writeln!(statements, "deposit a{a} {q}"),
                3 => writeln!(statements, "grant a{a} {q}"),
                4 => writeln!(statements, "withdraw a{a} {q}"),
                5 => {
                    if offered.insert(b, a).is_some() {
                        return Err((27, i));
                    }
                    writeln!(statements, "offer c{b} a{a} {q}")
                }
                6 if offered.remove(&b) == Some(a) => writeln!(statements, "cancel c{b} a{a}"),
                7 => writeln!(statements, "pay a{a} a{b} {q}"),
                _ => return Err((18, i)),
            }
            .map_err(|_| (11, i))?;
        }
        end(&mut input)?;
        let (guard, _) = self.lock(true)?;
        let mut projected = if project {
            projection::load(&self.file, n)
        } else {
            None
        };
        let current = match &projected {
            Some((_, version)) => version.clone(),
            None => self.store.read_versioned().map_err(|_| (10, 0))?.1,
        };
        if revision(&current)? != expected {
            return Err((19, 0));
        }
        drop(guard);
        if identity(&self.file)? != self.identity {
            return Err((18, 0));
        }
        let committed = match &mut projected {
            Some((store, _)) => store.add_at(&statements, &current),
            None => self.store.add_at(&statements, &current),
        }
        .map_err(|msg| {
            if msg.starts_with("ledger_changed:") {
                (19, 0)
            } else if msg.starts_with("statement ") && msg.ends_with("; nothing was added") {
                let idx = msg
                    .split([' ', ':'])
                    .nth(1)
                    .and_then(|n| n.parse::<usize>().ok())
                    .unwrap_or(1);
                (7, idx.saturating_sub(1))
            } else {
                (21, 0)
            }
        })?;
        let next = revision(&committed).map_err(|_| (21, 0))?;
        out.write_all(&next).map_err(|_| (21, 0))?;
        for word in [
            self.scope.remaining - total,
            self.scope.writes - n as u64,
            total,
            n as u64,
        ] {
            out.write_all(&word.to_le_bytes()).map_err(|_| (21, 0))?
        }
        out.flush().map_err(|_| (21, 0))
    }
}
