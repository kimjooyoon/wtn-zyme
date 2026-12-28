use super::{
    R, Value, array, hash, json,
    phases::{num, pin},
    references::LIFE,
};

fn header(row: &[Value]) -> R<(&Value, u64)> {
    let [scope, at, ..] = row else {
        return Err((27, 2));
    };
    let [sha, run, attempt, platform, flags] = array(scope, 2)? else {
        return Err((27, 2));
    };
    let clock = num(at)?;
    if !pin(sha, 40)
        || !pin(flags, 64)
        || !matches!(platform.as_str(), Some("arm64_linux" | "arm64_apple"))
        || num(run)? == 0
        || num(attempt)? == 0
        || clock == 0
    {
        return Err((27, 2));
    }
    Ok((scope, clock))
}

fn artifacts(row: &[Value], role: u64) -> R<(&Value, u64)> {
    let [_, _, tag, files, fresh, total, hits, exe] = row else {
        return Err((27, 2));
    };
    let lib = array(files, 2)?;
    let flags = num(fresh)?;
    let size = num(total)?;
    let reused = num(hits)?;
    let shared = flags.count_ones() as u64;
    if tag != role
        || flags > 7
        || !(4..=4096).contains(&size)
        || reused < shared
        || reused > size - (3 - shared)
        || !pin(exe, 64)
        || lib.len() != 3
        || lib.iter().any(|v| !pin(v, 64) || v == exe)
        || lib[0] == lib[1]
        || lib[0] == lib[2]
        || lib[1] == lib[2]
    {
        return Err((27, 2));
    }
    Ok((&lib[0], flags))
}

pub(crate) fn select(producer: &Value, request: &Value) -> R<Value> {
    let before = array(producer, 2)?;
    let after = array(request, 3)?;
    let (source, start) = header(before)?;
    let (target, end) = header(after)?;
    let (lib, _) = artifacts(before, 0)?;
    let observed = after.len() != 2;
    let (same, hits) = if observed {
        let (code, mask) = artifacts(after, 1)?;
        (code == lib, mask)
    } else {
        (false, 0)
    };
    let reason = if source != target {
        1
    } else if end < start {
        2
    } else if end - start >= LIFE {
        3
    } else if !observed {
        0
    } else if !same {
        4
    } else if hits & 1 == 0 {
        5
    } else if (1..=2).any(|i| after[3][i] == before[3][i]) {
        6
    } else {
        0
    };
    let key = hash(&json!([55, 9, 1, LIFE, producer, request]));
    Ok(json!([
        55,
        9,
        key,
        reason,
        observed,
        reason == 0 && observed,
        false
    ]))
}
