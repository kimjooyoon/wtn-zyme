use super::*;

struct Lease {
    owner: u64,
    patch: Cell,
    phase: &'static str,
}

pub(super) fn reservation(image: &Value, events: &Value) -> Option<Value> {
    let mut cell = Cell::parse(image)?;
    let mut leases = BTreeMap::new();
    let mut active = None;
    let mut published = None;
    let mut receipts = vec![];
    for event in rows(events, 1, 192)? {
        match event.as_array()?.as_slice() {
            [op, token, owner, patch] if op == "reserve" => {
                let token = id(token)?;
                let owner = id(owner)?;
                let patch = Cell::parse(patch)?;
                if active.is_some()
                    || published.is_some()
                    || leases.contains_key(&token)
                    || patch.key != cell.key
                    || patch.rev != cell.rev
                    || leases.len() == 64
                {
                    return None;
                }
                leases.insert(
                    token,
                    Lease {
                        owner,
                        patch,
                        phase: "reserved",
                    },
                );
                active = Some(token);
                receipts.push((token, "reserved"));
            }
            [op, token, owner] if op == "cancel" || op == "publish" => {
                let token = id(token)?;
                let lease = leases.get_mut(&token)?;
                if lease.owner != id(owner)? {
                    return None;
                }
                if active == Some(token) {
                    active = None;
                    if op == "cancel" {
                        lease.phase = "withdrawn";
                    } else {
                        if !cell.update(lease.patch)? {
                            return None;
                        }
                        lease.phase = "published";
                        published = Some(lease.owner);
                    }
                }
                receipts.push((token, lease.phase));
            }
            _ => return None,
        }
    }
    Some(json!([cell.image(), published, receipts]))
}

#[derive(Clone, Copy)]
struct Event {
    writer: usize,
    publish: bool,
}

fn trace(events: &Value, n: usize) -> Option<Vec<Event>> {
    rows(events, 2 * n, 2 * n)?
        .iter()
        .map(|v| {
            let [op, writer] = row(v)?;
            let writer = bounded(writer, 1, n as u64)? as usize;
            let publish = match op.as_str()? {
                "compare" => false,
                "publish" => true,
                _ => return None,
            };
            Some(Event { writer, publish })
        })
        .collect()
}

#[derive(PartialEq)]
struct Outcome {
    tip: u64,
    winner: usize,
    appends: Vec<usize>,
}

fn simulate(base: Cell, events: &[Event]) -> Option<Outcome> {
    let mut cell = base;
    let mut compared = BTreeMap::new();
    let mut completed = BTreeSet::new();
    let mut winner = None;
    let mut appends = vec![];
    for &Event { writer, publish } in events {
        if publish {
            let eligible = compared.remove(&writer)?;
            if !completed.insert(writer) {
                return None;
            }
            if eligible
                && cell.update(Cell {
                    value: writer as u64,
                    ..base
                })?
            {
                winner = Some(writer);
                appends.push(writer);
            }
        } else if completed.contains(&writer)
            || compared.insert(writer, cell.rev == base.rev).is_some()
        {
            return None;
        }
    }
    if !compared.is_empty() {
        return None;
    }
    Some(Outcome {
        tip: cell.rev,
        winner: winner?,
        appends,
    })
}

pub(super) fn replay(
    image: &Value,
    seed: &Value,
    writers: &Value,
    events: &Value,
    reply: &Value,
) -> Option<Value> {
    let base = Cell::parse(image)?;
    let seed = seed.as_u64()?;
    let n = bounded(writers, 2, 64)? as usize;
    let trace = trace(events, n)?;
    let outcome = simulate(base, &trace)?;
    let [writer, committed, revision] = row(reply)?;
    let writer = bounded(writer, 1, n as u64)? as usize;
    let won = outcome.winner == writer;
    if (committed.as_bool()?, revision.as_u64()?) == (won, outcome.tip) {
        return None;
    }
    let reduced: Vec<_> = trace
        .into_iter()
        .filter(|e| e.writer == writer || e.writer == outcome.winner)
        .collect();
    if simulate(base, &reduced)? != outcome {
        return None;
    }
    let witness: Vec<_> = reduced
        .into_iter()
        .map(|e| (if e.publish { "publish" } else { "compare" }, e.writer))
        .collect();
    Some(json!([
        seed,
        [writer, won, outcome.tip],
        witness,
        [
            [base.rev, outcome.tip, n, n - 1],
            [outcome.winner],
            outcome.appends
        ]
    ]))
}
