use super::*;
use crate::judgment;
use wtn_zyme::book::fused::events::{Batch, MAX_BYTES, MAX_FRAME, MAX_ROWS};

fn number(s: &str, max: u64) -> R<u64> {
    s.parse::<u64>()
        .ok()
        .filter(|n| (1..=max).contains(n))
        .ok_or((18, 0))
}

fn check_names(doc: &Ledger, parts: &[&str]) -> R<()> {
    for (i, part) in parts.iter().enumerate() {
        let mut words = part.split(' ');
        let who = match words.next() {
            Some("pay") => words.nth(1),
            Some("deposit" | "grant") => words.next(),
            Some("offer") => words.nth(3),
            _ => None,
        };
        if who.is_some_and(|name| !doc.knows(name) && doc.like(name).is_some()) {
            return Err((26, i + 1));
        }
    }
    Ok(())
}

impl Host {
    pub fn commit_events(
        root: &Path,
        words: &[String],
        input: impl Read,
        mut out: impl Write,
    ) -> R<bool> {
        let [rev, tag, approved, verbs, rows, bytes, reads, lo, hi] = words else {
            return Err((27, 2));
        };
        let pin = revision(rev)?;
        let seal = revision(tag)?;
        let digest = revision(approved)?;
        let verbs = number(verbs, (1 << 19) - 1)?;
        let rows = number(rows, MAX_ROWS as u64)? as usize;
        let bytes = number(bytes, MAX_BYTES as u64)? as usize;
        let reads = number(reads, 31)? as u8;
        let scope = Scope::read_claims(&[lo.clone(), hi.clone()])?;
        let cap = MAX_FRAME - MAX_BYTES + bytes;
        let mut frame = Vec::new();
        input
            .take(cap as u64 + 1)
            .read_to_end(&mut frame)
            .map_err(|_| (11, 0))?;
        if frame.len() > cap {
            return Err((4, 0));
        }
        let batch = Batch::open(&frame, &pin, &seal, &digest)?;
        if batch.verbs & !verbs != 0
            || batch.count > rows
            || batch.statements.len() > bytes
            || batch.required_reads() & !reads != 0
        {
            return Err((18, 0));
        }
        scope.permit_phases(batch.reads.bounds())?;
        let mut host = Self::access(root, scope, false)?;
        let (guard, _) = host.lock(true)?;
        let parts: Vec<_> = batch.statements.lines().collect();
        let (before, version) = host.store.read_versioned().map_err(|_| (10, 0))?;
        if revision(&version)? != pin {
            return Err((19, 0));
        }
        check_names(before, &parts)?;
        let decision = judgment::capture(before, batch.statements);
        let started = Cell::new(0);
        drop(guard);
        let next = match host.store.add_parts_observed(
            &parts,
            &version,
            |_| started.set(started.get() + 1),
            |_, _| (),
        ) {
            Ok((next, ())) => next,
            Err(e) => {
                return match started.get() {
                    0 if e.starts_with("ledger_changed:") => Err((19, 0)),
                    0 => Err((10, 0)),
                    i if i <= batch.count && reads & 16 != 0 => {
                        writeln!(out, "{}", lines::fault(&e))
                            .and_then(|_| out.flush())
                            .map_err(|_| (11, i))?;
                        Ok(false)
                    }
                    i if i <= batch.count => Err((26, i)),
                    _ => Err((21, 0)),
                };
            }
        };
        let doc = host
            .store
            .retained(&next)
            .map_err(|_| (21, 0))?
            .ok_or((21, 0))?;
        let view = render(&batch.reads, doc).map_err(|(_, i)| (21, i))?;
        let receipt = judgment::receipt(doc, batch.count, decision);
        writeln!(out, "{receipt}")
            .and_then(|_| out.write_all(&view))
            .and_then(|_| out.flush())
            .map_err(|_| (21, 0))?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests;
