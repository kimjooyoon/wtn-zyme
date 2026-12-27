use super::*;
use wtn_zyme::book::program::{MAX_FRAME, Program};

impl Host {
    pub fn commit_claims(
        dir: &Path,
        scope: Scope,
        expected: Revision,
        tag: Revision,
        input: impl Read,
        mut out: impl Write,
    ) -> R<()> {
        let mut frame = Vec::with_capacity(1024);
        input
            .take(MAX_FRAME as u64 + 1)
            .read_to_end(&mut frame)
            .map_err(|_| (13, 0))?;
        let program = Program::open_claims(&expected, &tag, &frame)?;
        drop(frame);
        if !program.covers(&scope.words()) {
            return Err((18, 0));
        }
        let mut host = Self::access(dir, scope, false)?;
        let (guard, _) = host.lock(true)?;
        let (doc, current) = host.store.read_versioned().map_err(|_| (10, 0))?;
        if revision(&current)? != expected {
            return Err((19, 0));
        }
        for (i, event) in program.claims().enumerate() {
            eligible(doc, event).ok_or((7, i))?;
        }
        drop(guard);
        let (rows, n, _, ids) = program.into_batch();
        let next = host.commit_at(&rows, &current, None)?;
        let doc = host
            .store
            .retained(&hex::encode(next))
            .map_err(|_| (21, 0))?
            .ok_or((21, 0))?;
        writeln!(out, "{{\"added\":{n}}}").map_err(|_| (21, 0))?;
        native(doc, ids, true, out).map_err(|(_, i)| (21, i))
    }
}
