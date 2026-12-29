use super::*;
use crate::judgment;
use wtn_zyme::book::fused::events::{Batch, MAX_BYTES, MAX_FRAME, MAX_ROWS};
use wtn_zyme::book::{
    fused::{matrix, snapshot, windows},
    phase::sweep::MAX_READS,
};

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

struct Grant {
    pin: Revision,
    seal: Revision,
    digest: Revision,
    verbs: u64,
    rows: usize,
    bytes: usize,
    reads: u8,
    scope: Scope,
}

impl Grant {
    fn read(words: &[String], input: impl Read, max: usize) -> R<(Self, Vec<u8>)> {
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
        let cap = max - MAX_BYTES + bytes;
        let mut frame = Vec::new();
        input
            .take(cap as u64 + 1)
            .read_to_end(&mut frame)
            .map_err(|_| (11, 0))?;
        if frame.len() > cap {
            return Err((4, 0));
        }
        Ok((
            Self {
                pin,
                seal,
                digest,
                verbs,
                rows,
                bytes,
                reads,
                scope,
            },
            frame,
        ))
    }

    fn submit<Q>(
        self,
        root: &Path,
        batch: Batch<'_, Q>,
        bounds: [u16; 2],
        mut out: impl Write,
        project: impl FnOnce(&Q, &Ledger, &str) -> R<Vec<u8>>,
    ) -> R<bool> {
        let Self {
            pin,
            verbs,
            rows,
            bytes,
            reads,
            scope,
            ..
        } = self;
        if batch.verbs & !verbs != 0
            || batch.count > rows
            || batch.statements.len() > bytes
            || batch.required_reads() & !reads != 0
        {
            return Err((18, 0));
        }
        scope.permit_phases(bounds)?;
        let mut host = Host::access(root, scope, false)?;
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
        let view = project(&batch.reads, doc, &next).map_err(|(_, i)| (21, i))?;
        let receipt = judgment::receipt(doc, batch.count, decision);
        writeln!(out, "{receipt}")
            .and_then(|_| out.write_all(&view))
            .and_then(|_| out.flush())
            .map_err(|_| (21, 0))?;
        Ok(true)
    }
}

impl Host {
    pub fn commit_events(
        root: &Path,
        words: &[String],
        input: impl Read,
        out: impl Write,
    ) -> R<bool> {
        let (grant, frame) = Grant::read(words, input, MAX_FRAME)?;
        let batch = Batch::open(&frame, &grant.pin, &grant.seal, &grant.digest)?;
        let bounds = batch.reads.bounds();
        grant.submit(root, batch, bounds, out, |plan, doc, _| render(plan, doc))
    }

    pub fn commit_snapshot(
        root: &Path,
        words: &[String],
        input: impl Read,
        out: impl Write,
    ) -> R<bool> {
        let [base @ .., reads, reply] = words else {
            return Err((27, 2));
        };
        let reads = number(reads, MAX_READS as u64)? as usize;
        let reply = number(reply, windows::MAX_VIEW as u64)? as usize;
        let (grant, frame) = Grant::read(base, input, snapshot::MAX_FRAME)?;
        let batch =
            snapshot::Commit::open_snapshot(&frame, &grant.pin, &grant.seal, &grant.digest)?;
        let view = &batch.reads;
        if view.reads() > reads || view.view_bound() > reply {
            return Err((18, 0));
        }
        let bounds = view.bounds();
        grant.submit(root, batch, bounds, out, |plan, doc, _| {
            plan.render(doc.day, sweep::lookup(doc))
        })
    }
    pub fn commit_matrix(
        root: &Path,
        words: &[String],
        input: impl Read,
        out: impl Write,
    ) -> R<bool> {
        let [base @ .., positions, view] = words else {
            return Err((27, 2));
        };
        let positions = number(positions, MAX_READS as u64)? as usize;
        let view = number(view, windows::MAX_VIEW as u64)? as usize;
        let (grant, frame) = Grant::read(base, input, matrix::MAX_FRAME)?;
        let batch = matrix::Commit::open_matrix(&frame, &grant.pin, &grant.seal, &grant.digest)?;
        let bounds = batch.reads.bounds();
        if batch.reads.positions() > positions || batch.reads.limit() > view {
            return Err((18, 0));
        }
        grant.submit(root, batch, bounds, out, |plan, doc, next| {
            matrix::project(plan, revision(next)?, doc.day, sweep::lookup(doc))
        })
    }

    pub fn commit_windows(
        root: &Path,
        words: &[String],
        input: impl Read,
        out: impl Write,
    ) -> R<bool> {
        Self::submit_windows(root, words, input, out, false)
    }

    pub fn commit_window_program(
        root: &Path,
        words: &[String],
        input: impl Read,
        out: impl Write,
    ) -> R<bool> {
        Self::submit_windows(root, words, input, out, true)
    }

    fn submit_windows(
        root: &Path,
        words: &[String],
        input: impl Read,
        out: impl Write,
        program: bool,
    ) -> R<bool> {
        let [base @ .., positions, view] = words else {
            return Err((27, 2));
        };
        let positions = number(positions, MAX_READS as u64)? as usize;
        let view = number(view, windows::MAX_VIEW as u64)? as usize;
        let limit = if program {
            windows::PROGRAM_LIMIT
        } else {
            windows::MAX_FRAME
        };
        let (grant, frame) = Grant::read(base, input, limit)?;
        let open = if program {
            windows::Commit::open_program
        } else {
            windows::Commit::open_windows
        };
        let batch = open(&frame, &grant.pin, &grant.seal, &grant.digest)?;
        let bounds = batch.reads.bounds();
        if batch.reads.positions() > positions || batch.reads.view_bound() > view {
            return Err((18, 0));
        }
        grant.submit(root, batch, bounds, out, |plan, doc, _| {
            plan.snapshot(doc.day, sweep::lookup(doc))
        })
    }
}

#[cfg(test)]
mod tests;
