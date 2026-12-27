mod market;
use super::*;
use serde_json::Value;
use wtn_zyme::book::{
    post,
    program::{Grant, MAX_FRAME, Program},
    selection,
};

fn packet(input: impl Read, limit: usize) -> R<Vec<u8>> {
    let mut frame = Vec::with_capacity(1024);
    input
        .take(limit as u64 + 1)
        .read_to_end(&mut frame)
        .map_err(|_| (13, 0))?;
    if frame.len() > limit {
        return Err((4, 0));
    }
    Ok(frame)
}

fn select(scope: &Scope, frame: &[u8], modular: bool, writing: bool) -> R<(u16, Vec<u16>)> {
    let (actor, ids) = selection::decode(frame, modular)?;
    let mask = scope.words()[0];
    let allowed = if writing {
        mask & 259 == 259
    } else {
        mask == 3
    };
    if !allowed || ids.len() as u64 > scope.writes {
        return Err((18, 0));
    }
    let who = u64::from(actor);
    scope.permit([0, who, 0, 0], 0, 0)?;
    for (i, &id) in ids.iter().enumerate() {
        scope.permit([1, who, id.into(), 0], 0, i)?;
    }
    Ok((actor, ids))
}

fn terms(doc: &Ledger, actor: u16, ids: Vec<u16>, limits: Grant) -> R<Vec<(u16, u32)>> {
    let [.., limit, step, _] = limits;
    let who = u64::from(actor);
    let p = purse(doc, who);
    let mut available = p.free.checked_add(p.earned).ok_or((7, 0))?;
    let mut budget = limit;
    let mut terms = Vec::with_capacity(ids.len());
    for (i, id) in ids.into_iter().enumerate() {
        let Some((false, bond)) = standing(doc, who, id.into()) else {
            return Err((7, i));
        };
        if bond > step {
            return Err((18, i));
        }
        budget = budget.checked_sub(bond).ok_or((18, i))?;
        available = available.checked_sub(bond).ok_or((7, i))?;
        terms.push((id, u32::try_from(bond).map_err(|_| (7, i))?));
    }
    Ok(terms)
}

impl Host {
    pub fn plan_claims(
        dir: &Path,
        scope: Scope,
        expected: Revision,
        modular: bool,
        input: impl Read,
    ) -> R<Value> {
        let (actor, ids) = select(&scope, &packet(input, MAX_FRAME)?, modular, false)?;
        let limits = scope.words();
        let mut host = Self::access(dir, scope, false)?;
        let (guard, _) = host.lock(true)?;
        let (doc, current) = host.store.read_versioned().map_err(|_| (10, 0))?;
        if revision(&current)? != expected {
            return Err((19, 0));
        }
        let terms = terms(doc, actor, ids, limits)?;
        drop(guard);
        drop(host);
        if modular {
            return selection::compile(expected, actor, &terms)?.draft();
        }
        wtn_zyme::book::draft::synthesize(&Value::String(current), actor, &terms)
    }

    pub fn commit_claims(
        dir: &Path,
        scope: Scope,
        expected: Revision,
        tag: Revision,
        input: impl Read,
        out: impl Write,
    ) -> R<()> {
        let frame = packet(input, MAX_FRAME)?;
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
        host.finish_claims(&rows, &current, n, ids, out)
    }

    pub fn commit_selection(
        dir: &Path,
        scope: Scope,
        expected: Revision,
        tag: Revision,
        input: impl Read,
        out: impl Write,
    ) -> R<()> {
        Self::apply_selection(dir, scope, expected, tag, packet(input, MAX_FRAME)?, out)
    }

    pub fn commit_approved(
        dir: &Path,
        scope: Scope,
        expected: Revision,
        tag: Revision,
        input: impl Read,
        out: impl Write,
    ) -> R<()> {
        let draft = packet(input, selection::MAX_DRAFT)?;
        let frame = selection::approved_frame(&draft, &expected, &tag, &scope.words())?;
        drop(draft);
        Self::apply_selection(dir, scope, expected, tag, frame, out)
    }

    fn apply_selection(
        dir: &Path,
        scope: Scope,
        expected: Revision,
        tag: Revision,
        frame: Vec<u8>,
        out: impl Write,
    ) -> R<()> {
        let (actor, ids) = select(&scope, &frame, true, true)?;
        let limits = scope.words();
        let mut host = Self::access(dir, scope, false)?;
        let (guard, _) = host.lock(true)?;
        let (doc, current) = host.store.read_versioned().map_err(|_| (10, 0))?;
        if revision(&current)? != expected {
            return Err((19, 0));
        }
        let terms = terms(doc, actor, ids, limits)?;
        drop(guard);
        selection::compile(expected, actor, &terms)?.authorize(&frame, &tag, &limits)?;
        let n = terms.len();
        let mut rows = String::with_capacity((16 + actor.max(1).ilog10() as usize) * n);
        for (i, (id, bond)) in terms.into_iter().enumerate() {
            post::claim_statement(&mut rows, [8, actor.into(), id.into(), bond.into()])
                .ok_or((27, i))?;
            rows.push('\n');
        }
        host.finish_claims(&rows, &current, n, std::iter::once((actor, None)), out)
    }

    fn finish_claims(
        &mut self,
        rows: &str,
        current: &str,
        n: usize,
        ids: impl ExactSizeIterator<Item = Query>,
        mut out: impl Write,
    ) -> R<()> {
        let next = self.commit_at(rows, current, None)?;
        let doc = self
            .store
            .retained(&hex::encode(next))
            .map_err(|_| (21, 0))?
            .ok_or((21, 0))?;
        writeln!(out, "{{\"added\":{n}}}").map_err(|_| (21, 0))?;
        native(doc, ids, true, out).map_err(|(_, i)| (21, i))
    }
}
