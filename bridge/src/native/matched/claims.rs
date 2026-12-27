use super::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use wtn_zyme::book::program::{MAX_FRAME, Program};

#[derive(Deserialize, Serialize)]
#[serde(untagged)]
enum Select {
    Run(u16, u16, u16, u32),
    List(u16, Vec<u16>),
}

fn packet(input: impl Read) -> R<Vec<u8>> {
    let mut frame = Vec::with_capacity(1024);
    input
        .take(MAX_FRAME as u64 + 1)
        .read_to_end(&mut frame)
        .map_err(|_| (13, 0))?;
    if frame.len() > MAX_FRAME {
        return Err((4, 0));
    }
    Ok(frame)
}

fn select(scope: &Scope, frame: &[u8]) -> R<(u16, Vec<u16>)> {
    let request: Select = serde_json::from_slice(frame).map_err(|_| (13, 0))?;
    if serde_json::to_vec(&request).map_err(|_| (13, 0))? != frame {
        return Err((27, 0));
    }
    let (actor, ids) = match request {
        Select::Run(actor, start, step, n) => {
            if step == 0
                || !(1..=MAX_EVENTS as u32).contains(&n)
                || u64::from(start) + u64::from(n - 1) * u64::from(step) > 65535
            {
                return Err((4, 0));
            }
            (actor, (0..n).map(|i| start + step * i as u16).collect())
        }
        Select::List(actor, ids) => (actor, ids),
    };
    if !(1..=MAX_EVENTS).contains(&ids.len()) {
        return Err((4, 0));
    }
    if scope.words()[0] != 3 || ids.len() as u64 > scope.writes {
        return Err((18, 0));
    }
    let who = u64::from(actor);
    scope.permit([0, who, 0, 0], 0, 0)?;
    for (i, &id) in ids.iter().enumerate() {
        scope.permit([1, who, id.into(), 0], 0, i)?;
    }
    Ok((actor, ids))
}

impl Host {
    pub fn plan_claims(dir: &Path, scope: Scope, expected: Revision, input: impl Read) -> R<Value> {
        let (actor, ids) = select(&scope, &packet(input)?)?;
        let [.., limit, step, _] = scope.words();
        let mut host = Self::access(dir, scope, false)?;
        let (guard, _) = host.lock(true)?;
        let (doc, current) = host.store.read_versioned().map_err(|_| (10, 0))?;
        if revision(&current)? != expected {
            return Err((19, 0));
        }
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
        drop(guard);
        drop(host);
        wtn_zyme::book::draft::synthesize(&Value::String(current), actor, &terms)
    }

    pub fn commit_claims(
        dir: &Path,
        scope: Scope,
        expected: Revision,
        tag: Revision,
        input: impl Read,
        mut out: impl Write,
    ) -> R<()> {
        let frame = packet(input)?;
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
