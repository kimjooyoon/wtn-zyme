mod prefer;
mod profile;
use super::{
    R, Value, hash, json, list, n,
    quotes::{artifact, paired},
};
use crate::book::post;
pub(crate) use prefer::prefer;
pub(crate) use profile::Profile;

pub(crate) fn route(scope: &Value, rows: &Value) -> R<Value> {
    let [request, grant, tag, exe, initial, results, extra @ ..] = list(scope)? else {
        return Err((27, 0));
    };
    let size = artifact(initial)?;
    let compiled = match list(request)? {
        [op, mode, rev, writes, reads] if *op == 64 && *mode == 80 => {
            let review = post::preview(&Value::from(81), rev, writes, reads, grant)?;
            if review[4] != 0 {
                return Err((31, 2));
            }
            review
        }
        [op, mode, draft, approved, auth]
            if *op == 64 && *mode == 85 && approved == tag && auth == grant =>
        {
            crate::book::selection::prepare(draft, approved, auth)?
        }
        [op, mode, draft, approved, auth]
            if *op == 64 && *mode == 91 && approved == tag && auth == grant =>
        {
            crate::book::market::prepare(draft, approved, auth)?
        }
        [op, mode, draft, approved, auth]
            if *op == 64 && *mode == 95 && approved == tag && auth == grant =>
        {
            crate::book::market::seal_approval(draft, approved, auth)?
        }
        _ => return Err((31, 1)),
    };
    if compiled[1][2] != initial[1] || &compiled[1][3] != tag {
        return Err((31, 2));
    }
    let [left, right] = list(results)? else {
        return Err((27, 3));
    };
    let [ledger, output] = list(left)? else {
        return Err((27, 3));
    };
    if left != right
        || ledger[1] == initial[1]
        || size.checked_add(super::n(&compiled[2][3])?) != Some(artifact(ledger)?)
        || artifact(output)? <= super::n(&compiled[2][2])?
    {
        return Err((31, 3));
    }
    match extra {
        [] if request[1] == 80 || request[1] == 85 => paired(4, scope, rows, exe),
        [stages] if request[1] == 95 => {
            let [mode, left, right, ceiling] = list(stages)? else {
                return Err((27, 6));
            };
            let policy = crate::book::market::Policy::parse(&request[2][3][0])?;
            if *mode != 96 || *ceiling != json!(policy.ceiling()) {
                return Err((31, 6));
            }
            check_samples::<3, 3>(left, rows, 0)?;
            check_samples::<2, 1>(right, rows, 1)?;
            paired(4, scope, rows, exe)
        }
        [stages] if request[1] == 91 => {
            let [mode, left, right] = list(stages)? else {
                return Err((27, 6));
            };
            if *mode != 90 {
                return Err((31, 6));
            }
            check_samples::<3, 3>(left, rows, 0)?;
            check_samples::<2, 2>(right, rows, 1)?;
            paired(4, scope, rows, exe)
        }
        [stages] if request[1] == 85 => paired(4, scope, rows, &pipeline(exe, stages, rows)?),
        _ => Err((27, 6)),
    }
}

fn pipeline(exe: &Value, stages: &Value, rows: &Value) -> R<Value> {
    let [wtn, adapter] = list(exe)? else {
        return Err((27, 3));
    };
    if let [mode, parts] = list(stages)?
        && *mode == 88
    {
        check_samples::<2, 2>(parts, rows, 1)?;
        return Ok(exe.clone());
    }
    let [mode, compiler, parts] = list(stages)? else {
        return Err((27, 6));
    };
    let bytes = artifact(adapter)?
        .checked_add(artifact(compiler)?)
        .ok_or((4, 6))?;
    if *mode != 84 || wtn[1] == adapter[1] || compiler[1] == adapter[1] || compiler[1] == wtn[1] {
        return Err((31, 6));
    }
    check_samples::<3, 3>(parts, rows, 1)?;
    Ok(json!([wtn, [bytes, hash(&json!([84, adapter, compiler]))]]))
}

fn sample<const N: usize>(record: &Value) -> R<[u64; N]> {
    let sample = super::numbers::<N>(record)?;
    if sample.contains(&0) {
        return Err((27, 6));
    }
    Ok(sample)
}

fn check_samples<const N: usize, const M: usize>(
    parts: &Value,
    rows: &Value,
    side: usize,
) -> R<()> {
    if list(parts)?.len() != 2 {
        return Err((31, 6));
    }
    for (i, window) in list(parts)?.iter().enumerate() {
        if list(window)?.len() != 25 {
            return Err((27, 6));
        }
        for (j, record) in list(window)?.iter().enumerate() {
            let (key, k, v) = if j < 20 {
                (
                    0,
                    j,
                    sample::<N>(record)?
                        .into_iter()
                        .try_fold(0u64, u64::checked_add)
                        .ok_or((4, 6))?,
                )
            } else {
                (1, j - 20, *sample::<M>(record)?.iter().max().unwrap())
            };
            if n(&rows[i][side][key][k])? != v {
                return Err((31, 6));
            }
        }
    }
    Ok(())
}
