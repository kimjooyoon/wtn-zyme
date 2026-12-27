use super::{R, Value, json, list, n, prefer};
use crate::checks::pin;
use sha2::{Digest, Sha256};

type Cost = [u64; 4];
type Windows = [[[Cost; 2]; 2]; 2];

pub(crate) struct Profile {
    digest: String,
    identity: Vec<Value>,
    answers: [Value; 4],
    costs: Windows,
}

fn check_source(source: &Value, artifact: &Value, cpu: &Value) -> R<u64> {
    match list(source)? {
        [sha] if pin(sha, 40) && artifact.is_null() => (),
        [sha, run, attempt] if pin(sha, 40) && n(run)? > 0 && n(attempt)? > 0 => {
            let [id, digest, name] = list(artifact)? else {
                return Err((31, 2));
            };
            let hex = digest
                .as_str()
                .and_then(|v| v.strip_prefix("sha256:"))
                .ok_or((31, 2))?;
            if n(id)? == 0
                || !pin(&json!(hex), 64)
                || !["l0", "l1", "z0", "z1"]
                    .iter()
                    .any(|lane| *name == format!("z5-{lane}-{attempt}"))
            {
                return Err((31, 2));
            }
        }
        _ => return Err((31, 2)),
    }
    let [v, arch, model, os, rust, line, page] = list(cpu)? else {
        return Err((31, 3));
    };
    if *v != 1
        || (*arch != "aarch64-apple-darwin" && *arch != "aarch64-unknown-linux-gnu")
        || [model, os, rust].iter().any(|s| {
            s.as_str().is_none_or(|s| {
                s.is_empty() || s.len() > 128 || !s.bytes().all(|b| b == 32 || b.is_ascii_graphic())
            })
        })
        || !matches!(n(line)?, 32 | 64 | 128 | 256)
        || !matches!(n(page)?, 4096 | 16384 | 65536)
    {
        return Err((31, 3));
    }
    n(page)
}

fn comparison(costs: &Windows, k: usize, p: usize, r: usize) -> (Cost, Cost, Cost, u8) {
    let candidate = costs[k][p][1];
    let (base, size) = if r == 2 {
        (costs[0][p][1], 100)
    } else {
        (costs[r][p][0], 97)
    };
    let limits = [97, 103, 103, size];
    let mut failures = 0;
    for i in 0..4 {
        if u128::from(candidate[i]) * 100 > u128::from(base[i]) * u128::from(limits[i]) {
            failures |= 1 << i
        }
    }
    (base, candidate, limits, failures)
}

impl Profile {
    pub(crate) fn decode(bytes: &[u8], expected: &str) -> R<Self> {
        if bytes.len() > 16384 || hex::encode(Sha256::digest(bytes)) != expected {
            return Err((31, 0));
        }
        let raw = bytes.strip_suffix(b"\n").ok_or((27, 0))?;
        let doc: Value = serde_json::from_slice(raw).map_err(|_| (13, 0))?;
        let [kind, v, source, artifact, cpu, native, observations, cases] = list(&doc)? else {
            return Err((27, 0));
        };
        if *kind != 741 || *v != 1 || !pin(native, 40) || serde_json::to_vec(&doc).unwrap() != raw {
            return Err((31, 0));
        }
        let page = check_source(source, artifact, cpu)?;
        let policy = prefer::compile(observations)?;
        let scope = policy.scope;
        let answers = std::array::from_fn(|mask| policy.select(mask as u64));
        if list(cases)?.len() != 4
            || answers
                .iter()
                .enumerate()
                .any(|(m, a)| cases[m] != json!([a, scope[5][0]]))
        {
            return Err((31, 7));
        }
        let mut costs: Windows = [[[[0; 4]; 2]; 2]; 2];
        for (series, values) in costs.iter_mut().zip(policy.results) {
            *series = serde::Deserialize::deserialize(&values[5]).map_err(|_| (27, 5))?;
            if series.iter().flatten().any(|c| !c[2].is_multiple_of(page)) {
                return Err((31, 5));
            }
        }
        for p in 0..2 {
            for k in 0..2 {
                for r in 0..=1 + k {
                    let flag = if r == 2 {
                        policy.delta[p] != 0
                    } else {
                        policy.flags[k][p] & (1 << r) != 0
                    };
                    if flag != (comparison(&costs, k, p, r).3 != 0) {
                        return Err((31, 6));
                    }
                }
            }
        }
        let identity = vec![
            json!([741, 1, expected, source, native, false]),
            json!(["host", cpu]),
            json!(["artifact", artifact]),
            json!(["input", scope[4], scope[2], scope[1][9]]),
            json!(["binary", scope[3]]),
            json!(["output", scope[5][0]]),
        ];
        Ok(Self {
            digest: expected.into(),
            identity,
            answers,
            costs,
        })
    }

    pub(crate) fn read(&self, args: &[Value]) -> R<(Vec<Value>, Value)> {
        let (q, anchor) = match args {
            [mask, digest] => (std::slice::from_ref(mask), Some(digest)),
            [q @ .., digest] if q.len() == 3 => (q, Some(digest)),
            _ => (args, None),
        };
        if anchor.is_some_and(|v| v != &self.digest) {
            return Err((31, 1));
        }
        let rows = match q {
            [] => self.identity.clone(),
            [mask] => vec![self.answers.get(n(mask)? as usize).ok_or((27, 1))?.clone()],
            [target, pass, reference] => {
                let k = match n(target)? {
                    717 => 0,
                    727 => 1,
                    _ => return Err((27, 1)),
                };
                let p = n(pass)? as usize;
                let r = match n(reference)? {
                    0 => 0,
                    1 => 1,
                    717 if k == 1 => 2,
                    _ => return Err((27, 3)),
                };
                if p > 1 {
                    return Err((27, 2));
                }
                let (base, actual, limit, bits) = comparison(&self.costs, k, p, r);
                vec![json!([
                    742, target, pass, reference, base, actual, limit, bits, false
                ])]
            }
            _ => return Err((27, 1)),
        };
        Ok((rows, json!(["profile", 741, self.digest, q])))
    }
}
