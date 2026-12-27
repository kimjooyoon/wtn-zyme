use super::{R, Value, array, hash, json};
use std::collections::{BTreeMap, BTreeSet};

type Key<'a> = (&'a str, u64);
type Estimates<'a> = BTreeMap<(Key<'a>, u64), (u64, u64)>;

struct Point<'a> {
    tag: &'a str,
    host: &'a Value,
    cost: [u64; 2],
}

struct Window<'a> {
    run: u64,
    artifacts: BTreeSet<u64>,
    digests: BTreeSet<&'a str>,
    phases: BTreeMap<Key<'a>, Point<'a>>,
}

pub(super) fn num(v: &Value) -> R<u64> {
    v.as_u64().filter(|&n| n < (1 << 53)).ok_or((27, 0))
}

pub(super) fn pin(v: &Value, n: usize) -> bool {
    v.as_str().is_some_and(|s| {
        s.len() == n
            && s.bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
    })
}

fn label(v: &Value) -> R<&str> {
    v.as_str()
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 64
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_'))
        })
        .ok_or((27, 0))
}

pub(super) fn profile(v: &Value) -> R<()> {
    let [schema, target, cpu, os, rust, line, page] = array(v, 0)? else {
        return Err((27, 0));
    };
    if *schema != 1
        || !matches!(
            target.as_str(),
            Some("aarch64-apple-darwin" | "aarch64-unknown-linux-gnu")
        )
        || ![cpu, os, rust].iter().all(|s| {
            s.as_str().is_some_and(|t| {
                !t.is_empty()
                    && t.len() <= 128
                    && t.bytes().all(|b| b.is_ascii_graphic() || b == 32)
            })
        })
        || !num(line)?.is_power_of_two()
        || !num(page)?.is_power_of_two()
    {
        return Err((27, 0));
    }
    Ok(())
}

impl<'a> Window<'a> {
    fn read(v: &'a Value) -> R<Self> {
        let [source, jobs] = array(v, 0)? else {
            return Err((27, 0));
        };
        let [rev, run, attempt] = array(source, 0)? else {
            return Err((27, 0));
        };
        let run = num(run)?;
        let jobs = array(jobs, 0)?;
        if !pin(rev, 40) || run == 0 || num(attempt)? == 0 || jobs.len() != 4 {
            return Err((27, 0));
        }
        let mut phases = BTreeMap::new();
        let mut artifacts = BTreeSet::new();
        let mut digests = BTreeSet::new();
        for (i, job) in jobs.iter().enumerate() {
            let [lane, id, digest, host, rows] = array(job, i)? else {
                return Err((27, i));
            };
            let lane = label(lane)?;
            let rows = array(rows, i)?;
            if !matches!(lane.as_bytes(),[b'z'|b'l',n] if *n==b'0'+i as u8)
                || !jobs[0][0]
                    .as_str()
                    .is_some_and(|j| j.as_bytes().first() == lane.as_bytes().first())
                || !pin(digest, 64)
                || !digests.insert(digest.as_str().ok_or((27, i))?)
                || num(id)? == 0
                || !artifacts.insert(num(id)?)
                || rows.is_empty()
                || phases.len() + rows.len() > 128
            {
                return Err((27, i));
            }
            profile(host)?;
            for row in rows {
                let [id, tag, rc, ms, rss] = array(row, i)? else {
                    return Err((27, i));
                };
                let key = (lane, num(id)?);
                let point = Point {
                    tag: label(tag)?,
                    host,
                    cost: [num(ms)?, num(rss)?],
                };
                if key.1 == 0
                    || *rc != 0
                    || point.cost[1] == 0
                    || phases.insert(key, point).is_some()
                {
                    return Err((31, i));
                }
            }
        }
        Ok(Self {
            run,
            artifacts,
            digests,
            phases,
        })
    }
}

fn forecast<'a>(v: &'a Value, base: &str, old: &Window<'_>) -> R<Estimates<'a>> {
    let mut out = BTreeMap::new();
    if v.is_null() {
        return Ok(out);
    }
    let [seal, rows] = array(v, 0)? else {
        return Err((27, 0));
    };
    if *seal != base || array(rows, 0)?.len() > 256 {
        return Err((31, 0));
    }
    for (i, row) in array(rows, 0)?.iter().enumerate() {
        let [lane, id, metric, dir, max] = array(row, i)? else {
            return Err((27, i));
        };
        let key = (label(lane)?, num(id)?);
        let metric = num(metric)?;
        if !old.phases.contains_key(&key)
            || !matches!(metric, 504 | 505)
            || num(dir)? > 2
            || out.insert((key, metric), (num(dir)?, num(max)?)).is_some()
        {
            return Err((31, i));
        }
    }
    Ok(out)
}

fn review(key: Key<'_>, a: &Point<'_>, b: &Point<'_>, est: &Estimates<'_>) -> R<Value> {
    let (job, id) = key;
    let scope = hash(&json!([job, a.tag, a.host]));
    let mut expected = vec![];
    let mut actual = vec![];
    for (i, metric) in [504, 505].into_iter().enumerate() {
        let k = json!([metric, id, scope]);
        let (dir, limit) = est.get(&(key, metric)).copied().unwrap_or((0, u64::MAX));
        expected.push(json!([k, a.cost[i], dir, limit, 300]));
        actual.push(json!([k, b.cost[i]]));
    }
    crate::checks::gate(&Value::Array(expected), &Value::Array(actual))
}

pub(crate) fn compare(pair: &Value, policy: &Value) -> R<Value> {
    let [a, b] = array(pair, 0)? else {
        return Err((27, 0));
    };
    let old = Window::read(a)?;
    let new = Window::read(b)?;
    if old.run >= new.run
        || !old.artifacts.is_disjoint(&new.artifacts)
        || !old.digests.is_disjoint(&new.digests)
    {
        return Err((31, 0));
    }
    let base = hash(a);
    let est = forecast(policy, &base, &old)?;
    let mut ok = true;
    let mut coverage = [0usize; 7];
    let mut counts = [[0usize; 3]; 2];
    let mut peak = [Value::Null, Value::Null];
    let mut high = [0; 2];
    let mut sites = vec![];
    let keys: BTreeSet<_> = old
        .phases
        .keys()
        .chain(new.phases.keys())
        .copied()
        .collect();
    for key @ (job, id) in keys {
        let from = old.phases.get(&key);
        let to = new.phases.get(&key);
        if let Some(p) = to {
            for i in 0..2 {
                if peak[i].is_null() || high[i] < p.cost[i] {
                    high[i] = p.cost[i];
                    peak[i] = json!([job, id, p.tag, p.cost[i]]);
                }
            }
        }
        let status = match (from, to) {
            (Some(_), None) => 3,
            (None, Some(_)) => 4,
            (Some(a), Some(b)) if a.tag != b.tag => 6,
            (Some(a), Some(b)) if a.host != b.host => 5,
            (Some(a), Some(b)) => {
                let report = review(key, a, b, &est)?;
                ok &= report[1] == true;
                coverage[0] += 1;
                let mut row = vec![json!(job), json!(id), json!(b.tag), json!(0)];
                for (i, count) in counts.iter_mut().enumerate() {
                    let r = &report[3][i];
                    count[num(&r[5])? as usize] += 1;
                    let code = if policy.is_null() {
                        Value::Null
                    } else {
                        r[1].clone()
                    };
                    row.push(json!([r[2], r[3], r[5], code]));
                }
                sites.push(Value::Array(row));
                continue;
            }
            _ => return Err((31, 0)),
        };
        ok = false;
        coverage[status] += 1;
        sites.push(json!([
            job,
            id,
            [from.map(|p| p.tag), to.map(|p| p.tag)],
            status
        ]));
    }
    let verdict = (!policy.is_null()).then_some(ok);
    let summary = [
        coverage[0],
        coverage[3],
        coverage[4],
        coverage[5],
        coverage[6],
    ];
    Ok(json!([
        55,
        3,
        hash(&json!([55, 3, pair, policy])),
        base,
        summary,
        peak,
        counts,
        verdict,
        sites,
        false
    ]))
}
