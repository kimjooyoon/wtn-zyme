use super::{
    R, Value, array, hash, json,
    phases::{num, pin, profile},
};
use std::{collections::BTreeSet, sync::OnceLock};

pub(super) const LIFE: u64 = 3600;

fn last_use(key: &Value, raw: &Value, receipt: &Value) -> Option<Value> {
    let [created, now, files] = raw.as_array()?.as_slice() else {
        return None;
    };
    let [cache, born, start, end, checked] = receipt.as_array()?.as_slice() else {
        return None;
    };
    let elapsed = |a: &Value, b: &Value| num(b).ok()?.checked_sub(num(a).ok()?);
    if cache != key
        || born != created
        || files != checked
        || elapsed(born, start)? >= LIFE
        || elapsed(start, end)? >= LIFE
        || elapsed(end, now)? >= LIFE
    {
        return None;
    }
    Some(json!([end, now, files]))
}

pub(crate) fn reuse(scope: &Value, raw: &Value, receipt: &Value) -> R<Value> {
    let first = review(scope, raw)?;
    let renewal = (first[3] == 4 && first[4] == 0)
        .then(|| last_use(&first[2], raw, receipt))
        .flatten();
    let used = renewal.is_some();
    let observed = renewal.as_ref().unwrap_or(raw);
    let decision = if used {
        review(scope, observed)?
    } else {
        first
    };
    Ok(json!([
        55,
        5,
        [55, 4, scope, observed],
        decision,
        used,
        false
    ]))
}

pub(super) fn steps() -> [Value; 2] {
    [
        json!({"name":"reference.key","id":"reference","if":"github.event_name == 'push' && github.ref == 'refs/heads/main'","run":"sh ci/references.sh key"}),
        json!({"name":"reference.store","if":"steps.reference.outputs.key != ''",
            "uses":super::ops()[1][3]["uses"],
            "with":{"path":"target/wtn-refs",
            "key":"zyme-wtn-v1-${{ steps.reference.outputs.key }}-${{ steps.reference.outputs.slot }}",
            "restore-keys":"zyme-wtn-v1-${{ steps.reference.outputs.key }}-"}}),
    ]
}

fn source(v: &Value) -> R<()> {
    let [repo, versions, old, new] = array(v, 1)? else {
        return Err((27, 1));
    };
    let batches = array(versions, 1)?;
    if repo != "kimjooyoon/wtn" || batches.len() != 4 || !pin(old, 64) || !pin(new, 64) {
        return Err((27, 1));
    }
    let mut seen = BTreeSet::new();
    for row in batches {
        let [sha, tree] = array(row, 1)? else {
            return Err((27, 1));
        };
        if !pin(sha, 40) || !pin(tree, 40) || !seen.insert(sha.as_str()) {
            return Err((27, 1));
        }
    }
    Ok(())
}

fn binaries(v: &Value) -> R<&[Value]> {
    let v = array(v, 2)?;
    if v.len() != 4 || !v.iter().all(|s| pin(s, 64)) {
        return Err((27, 2));
    }
    Ok(v)
}

fn runs(v: &Value) -> R<[u64; 2]> {
    let [a, b] = array(v, 3)? else {
        return Err((27, 3));
    };
    let mut ids = [0; 2];
    for (i, row) in [a, b].into_iter().enumerate() {
        let [run, zip] = array(row, 3)? else {
            return Err((27, 3));
        };
        let [head, id, attempt] = array(run, 3)? else {
            return Err((27, 3));
        };
        let [artifact, digest, name] = array(zip, 3)? else {
            return Err((27, 3));
        };
        ids[i] = num(id)?;
        let pass = num(attempt)?;
        if !pin(head, 40)
            || pass == 0
            || ids[i] == 0
            || num(artifact)? == 0
            || !digest
                .as_str()
                .and_then(|s| s.strip_prefix("sha256:"))
                .is_some_and(|s| pin(&json!(s), 64))
            || !["z0", "z1", "l0", "l1"]
                .iter()
                .any(|job| *name == format!("z5-{job}-{pass}"))
        {
            return Err((27, 3));
        }
    }
    if ids[0] >= ids[1] || a[0][0] == b[0][0] || a[1][0] == b[1][0] || a[1][1] == b[1][1] {
        return Err((31, 3));
    }
    Ok(ids)
}

fn table() -> R<&'static Value> {
    static SET: OnceLock<R<Value>> = OnceLock::new();
    SET.get_or_init(|| {
        let raw: Value =
            serde_json::from_str(include_str!("../../ci/references.json")).map_err(|_| (13, 0))?;
        let mut seen = BTreeSet::new();
        for row in array(&raw, 0)? {
            let [host, pins, files, evidence] = array(row, 0)? else {
                return Err((27, 0));
            };
            profile(host)?;
            source(pins)?;
            let files = binaries(files)?;
            if files
                .iter()
                .map(Value::as_str)
                .collect::<BTreeSet<_>>()
                .len()
                != 4
                || !seen.insert(hash(&json!([host, pins])))
            {
                return Err((31, 0));
            }
            runs(evidence)?;
        }
        Ok(raw)
    })
    .as_ref()
    .map_err(|e| *e)
}

pub(crate) fn review(scope: &Value, observation: &Value) -> R<Value> {
    let [host, inputs] = array(scope, 0)? else {
        return Err((27, 0));
    };
    profile(host)?;
    source(inputs)?;
    let records = array(table()?, 0)?;
    let record = records.iter().find(|r| &r[0] == host && &r[1] == inputs);
    let sample = if observation.is_null() {
        None
    } else {
        let [issued, now, digests] = array(observation, 2)? else {
            return Err((27, 2));
        };
        Some((num(issued)?, num(now)?, binaries(digests)?))
    };
    let Some(row) = record else {
        return Ok(json!([55, 4, null, 1, 0, [], false]));
    };
    let key = hash(&json!([
        55,
        4,
        1,
        LIFE,
        "--locked --release -Ctarget-cpu=native",
        row
    ]));
    let ids = runs(&row[3])?;
    let (reason, mask) = if let Some((issued, now, digests)) = sample {
        let mut mask = 0u8;
        for (i, value) in digests.iter().enumerate() {
            mask |= u8::from(value != &row[2][i]) << i;
        }
        let reason = if issued == 0 || issued > now {
            3
        } else if now - issued >= LIFE {
            4
        } else if mask != 0 {
            5
        } else {
            0
        };
        (reason, mask)
    } else {
        (2, 0)
    };
    Ok(json!([55, 4, key, reason, mask, ids, false]))
}
