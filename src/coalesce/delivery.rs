use super::*;

fn sealed(v: &Value) -> Option<(u64, Read, u64)> {
    let [job, s, r, k, p, handle] = row(v)?;
    Some((id(job)?, identity(s, r, k, p)?, id(handle)?))
}

pub(super) fn status(r: &Value, done: &Value, cut: Option<&Value>) -> Option<Value> {
    let tickets = queue(r, 1)?;
    let n = match cut {
        Some(mark) => bounded(mark, 0, tickets.len() as u64)? as usize,
        None => tickets.len(),
    };
    let (admitted, deferred) = tickets.split_at(n);
    let mut complete = BTreeMap::new();
    let mut handles = BTreeSet::new();
    for entry in rows(done, 0, n)? {
        let (job, read, handle) = sealed(entry)?;
        if !admitted
            .iter()
            .any(|t| t.id == job && t.job == job && t.read == read)
            || complete.insert(job, handle).is_some()
            || !handles.insert(handle)
        {
            return None;
        }
    }
    let mut ready = vec![];
    let mut pending = vec![];
    for t in admitted {
        if let Some(handle) = complete.get(&t.job) {
            ready.push([t.id, *handle]);
        } else if cut.is_none() || t.id == t.job {
            pending.push(t.id);
        }
    }
    if cut.is_some() {
        let refused: Vec<_> = deferred.iter().map(|t| t.id).collect();
        Some(json!([pending.is_empty(), pending, refused]))
    } else {
        Some(json!([ready, pending]))
    }
}

pub(super) fn late(late: &Value, seal: &Value) -> Option<Value> {
    let (ticket, requested) = read(late)?;
    let (job, prior, handle) = sealed(seal)?;
    if ticket == job {
        return None;
    }
    Some(if requested == prior {
        json!([ticket, "reuse", handle])
    } else {
        json!([ticket, "new", ticket])
    })
}

pub(super) fn fragment(
    r: &Value,
    seal: &Value,
    ticket: &Value,
    body: &Value,
    cursor: &Value,
    take: &Value,
    accepted: &Value,
) -> Option<Value> {
    let waiters = members(r)?;
    let (job, read, _) = sealed(seal)?;
    let ticket = id(ticket)?;
    if job != waiters[0].job || read != waiters[0].read || !waiters.iter().any(|t| t.id == ticket) {
        return None;
    }
    let hex = body.as_str()?;
    if hex.len() > 8192
        || !hex.len().is_multiple_of(2)
        || !hex
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return None;
    }
    let len = hex.len() / 2;
    let token = |offset: usize| {
        json!([
            ticket,
            offset,
            crate::library::hash(&json!([seal, ticket, hex, offset]))
        ])
    };
    let start = if cursor.is_null() {
        0
    } else {
        let [_, offset, _] = row(cursor)?;
        let at = bounded(offset, 0, len as u64)? as usize;
        if token(at) != *cursor {
            return None;
        }
        at
    };
    let end = len.min(start + bounded(take, 1, 4096)? as usize);
    let confirmed = start + bounded(accepted, 0, (end - start) as u64)? as usize;
    Some(json!([
        &hex[start * 2..end * 2],
        token(confirmed),
        confirmed == len
    ]))
}
