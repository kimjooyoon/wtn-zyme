use super::{OnceLock, R, Value, hash, json, list, n, pin, schema};
use crate::library::Bank;
use sha2::{Digest, Sha256};

macro_rules! order {
    ($file:literal) => {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/ecosystem/equivalence/order/received.",
            $file,
            ".json"
        ))
    };
}

pub mod purchase;

fn parse(data: &str) -> R<Value> {
    serde_json::from_str(data).map_err(|_| (27, 0))
}

fn clock() -> R<Value> {
    Ok(parse(order!("cases"))?["clock"].take())
}

fn keys() -> R<&'static [Value]> {
    list(&schema()["choose"][3])
}

fn put(nodes: &mut Vec<Value>, op: Value) -> usize {
    let index = nodes.len();
    nodes.push(op);
    index
}

pub(super) fn job() -> R<Value> {
    let clock = clock()?;
    let goals = list(&clock["goal"])?;
    let metrics = list(&schema()["metrics"])?;
    let mut nodes = (0..8).map(|i| json!([10, i])).collect::<Vec<_>>();
    let one = put(&mut nodes, json!([1, 1]));
    let scale = put(&mut nodes, json!([1, 10000]));
    let mut safe = None;
    let mut outputs = [None, None];
    for (i, key) in keys()?.iter().enumerate() {
        let row = metrics.iter().find(|m| m[0] == *key).ok_or((27, i))?;
        let tol = put(&mut nodes, json!([1, row[5]]));
        let goal = put(&mut nodes, json!([1, goals[i.min(2)]]));
        let weight = put(&mut nodes, json!([1, 1u64 << i]));
        let (a, b) = (i * 2, i * 2 + 1);
        let within = put(&mut nodes, json!([35, a, b]));
        safe = Some(match safe {
            None => within,
            Some(prev) => put(&mut nodes, json!([41, prev, within])),
        });
        let delta = put(&mut nodes, json!([43, a, b]));
        let change = put(&mut nodes, json!([34, delta, scale]));
        let margin = put(&mut nodes, json!([34, a, tol]));
        let threshold = put(&mut nodes, json!([32, margin, one]));
        let improved = put(&mut nodes, json!([35, change, threshold]));
        let ratio = put(&mut nodes, json!([38, a, b]));
        let met = put(&mut nodes, json!([35, ratio, goal]));
        for (sum, test) in outputs.iter_mut().zip([improved, met]) {
            let bit = put(&mut nodes, json!([45, test, weight]));
            *sum = Some(match sum {
                None => bit,
                Some(prev) => put(&mut nodes, json!([32, prev, bit])),
            });
        }
    }
    let selected = put(&mut nodes, json!([45, safe, outputs[0]]));
    nodes.push(json!([48, selected]));
    nodes.push(json!([48, outputs[1]]));
    Ok(json!([1, 0, [], nodes]))
}

struct Sample {
    mode: u64,
    index: usize,
    orders: u64,
    state: Value,
    chosen: u64,
    reached: u64,
    veto: Vec<u64>,
    values: Vec<Value>,
    reply: u64,
    scope: String,
    trace: Vec<Value>,
    resolved: bool,
    fragile: u64,
    sequence: Option<purchase::Evidence>,
}

struct Trials {
    samples: Vec<Sample>,
    program: String,
    record: Value,
}

fn positive(v: &Value) -> R<u64> {
    let x = n(v)?;
    if x == 0 || x > u64::MAX / 10000 {
        return Err((27, 0));
    }
    Ok(x)
}

fn trace(m: &Value, clock: &Value) -> R<(Vec<Value>, u64)> {
    if list(&m["pair"])?.len() != 4
        || list(&m["pair"])?.iter().any(|v| !pin(v, 64))
        || !pin(&m["raw"], 64)
        || list(&m["samples"])?.len() != 2
    {
        return Err((31, 0));
    }
    let mut out = vec![json!(["pair", m["pair"], m["raw"]])];
    let mut fragile = 0;
    for (j, (metric, count, medians)) in [(520, "runs", "ns"), (521, "rss", "rss")]
        .into_iter()
        .enumerate()
    {
        let series = list(&m["samples"][j])?;
        let len = series.len();
        if len % 2 == 0 || clock[count] != len {
            return Err((31, j));
        }
        let mut samples = [Vec::with_capacity(len), Vec::with_capacity(len)];
        let tolerance = n(&list(&schema()["metrics"])?
            .iter()
            .find(|row| row[0] == metric)
            .ok_or((27, j))?[5])?;
        let mut wins = 0;
        for (i, row) in series.iter().enumerate() {
            let [first, x, y] = list(row)? else {
                return Err((31, i));
            };
            if *first != i % 2 {
                return Err((31, i));
            }
            let (a, b) = if i % 2 == 0 {
                (positive(x)?, positive(y)?)
            } else {
                (positive(y)?, positive(x)?)
            };
            samples[0].push(a);
            samples[1].push(b);
            wins += usize::from(a.saturating_sub(b) * 10000 > a * tolerance);
        }
        let mut mad = [0; 2];
        for (k, values) in samples.iter_mut().enumerate() {
            values.sort_unstable();
            let median = values[len / 2];
            if m[medians][k] != median {
                return Err((31, k));
            }
            for v in values.iter_mut() {
                *v = v.abs_diff(median);
            }
            values.sort_unstable();
            mad[k] = values[len / 2];
        }
        let persistent = 2 * wins > len + 1;
        if !persistent {
            fragile |= 1 << j;
        }
        out.push(json!([
            "mad", metric, mad, wins, len, tolerance, persistent
        ]));
    }
    for (metric, sequence) in [520, 521].into_iter().zip(list(&m["samples"])?) {
        for (i, row) in list(sequence)?.iter().enumerate() {
            out.push(json!([metric, i, row]));
        }
    }
    Ok((out, fragile))
}

fn resolved_peak(m: &Value, history: &mut Vec<Value>) -> R<bool> {
    if m.get("idle").is_none() && m.get("above_idle").is_none() {
        return Ok(false);
    }
    let idle = list(&m["idle"])?;
    let rss = list(&m["samples"][1])?;
    if idle.is_empty() || idle.len() != rss.len() {
        return Err((31, 0));
    }
    let (mut bound, mut peak) = (0, u64::MAX);
    for (i, row) in idle.iter().enumerate() {
        let [first, x, y] = list(row)? else {
            return Err((31, i));
        };
        if *first != i % 2 {
            return Err((31, i));
        }
        bound = bound.max(positive(x)?).max(positive(y)?);
        peak = peak.min(positive(&rss[i][1])?).min(positive(&rss[i][2])?);
    }
    if m["above_idle"] != (peak > bound) {
        return Err((31, 1));
    }
    history.push(json!(["launch_peak", 521, peak, bound, idle]));
    Ok(peak > bound)
}

fn read(raw: &Value) -> R<Trials> {
    let b = &raw["batch"];
    let s = &raw["source"];
    let zip = &raw["artifact"];
    let host = &raw["host"];
    let p = &raw["phase"];
    let conf = parse(order!("confirm.cases"))?;
    let span = parse(order!("span.cases"))?;
    let direct = parse(order!("direct"))?;
    let cases = parse(order!("cases"))?;
    let refs = json!([cases["reference"], direct["source"], conf["source"]]);
    let machine = &b[4][0][3];
    let sequence = b[2][3] == json!([25]);
    let session = sequence || b[2][3] == json!([24]);
    let specs = if sequence {
        vec![(parse(order!("sequence.cases"))?, order!("sequence"))]
    } else if session {
        vec![(parse(order!("follow.cases"))?, order!("follow"))]
    } else {
        vec![(conf.clone(), order!("confirm")), (span, order!("span"))]
    };
    let group: Vec<_> = specs.iter().map(|(spec, _)| &spec["v"]).collect();
    let links: Vec<_> = group
        .iter()
        .enumerate()
        .rev()
        .map(|(i, v)| json!([i + 1, [v]]))
        .collect();
    if raw["v"] != 1
        || !pin(&s[0], 40)
        || n(&s[1])? == 0
        || n(&s[2])? == 0
        || n(&zip[0])? == 0
        || zip[2] != format!("z5-confirm-{}", s[2])
        || !zip[1]
            .as_str()
            .and_then(|x| x.strip_prefix("sha256:"))
            .is_some_and(|x| pin(&json!(x), 64))
        || host[1] != "aarch64-unknown-linux-gnu"
        || list(host)?.len() != 7
        || p[0] != 1281
        || p[1] != "confirm"
        || p[2] != 0
        || n(&p[3])? == 0
        || n(&p[4])? == 0
        || b[0] != 62
        || b[1] != hash(&b[2])
        || b[2][0] != 3
        || b[2][1] != s[0]
        || list(&b[2][2])?.len() != 1
        || !pin(&b[2][2][0], 64)
        || b[2][3] != json!(group)
        || b[2][4] != json!(links)
        || b[3] != "passed"
        || list(&b[4])?.len() != specs.len()
        || list(machine)?.len() != 4
        || list(machine)?.iter().any(|x| !pin(x, 64))
    {
        return Err((31, 0));
    }
    let src = job()?;
    let product = Bank::default().product(&src)?;
    let mut kernel = product.plan.kernel()?;
    let mut samples = vec![];
    let mut edges = vec![];
    let num = positive(&parse(order!("purchase.cases"))?["terms"][0])?;
    for (offset, (spec, code)) in specs.iter().enumerate() {
        let link = &b[4][offset];
        let mode = n(&spec["v"])?;
        let e = &link[4];
        let body =
            json!({"v":mode,"external_evidence":0,"source":refs,"loaded":machine,"confirmation":e});
        if link[0] != mode
            || link[1] != hash(&body)
            || link[2] != refs
            || link[3] != *machine
            || e["source"] != conf["source"]
            || e["checks"] != spec["expected"]
            || e["policy"] != hex::encode(Sha256::digest(code.as_bytes()))
            || list(&e["metrics"])?.len() != list(&spec["bench"])?.len()
        {
            return Err((31, offset));
        }
        edges.push(json!([mode, "verified_at", link[1]]));
        if session {
            let pairs: Vec<_> = list(&e["metrics"])?
                .iter()
                .map(|m| json!([m["pair"], m["size"]]))
                .collect();
            if hash(&json!(pairs)) != e["checks"]["series"] {
                return Err((31, offset));
            }
        }
        for (index, m) in list(&e["metrics"])?.iter().enumerate() {
            let label = &spec["bench"][index];
            let (orders, state, count) = match mode {
                22 => (num, label.clone(), 1),
                23 => (positive(&label[0])?, label[1].clone(), 1),
                24 | 25 => {
                    let action = match n(&label[2])? {
                        0 => "poll",
                        1 => "reread",
                        _ => return Err((31, index)),
                    };
                    (positive(&label[0])?, json!(action), positive(&label[1])?)
                }
                _ => return Err((31, offset)),
            };
            let [calls, frames, rpc, frame, reply] = list(&m["size"])? else {
                return Err((31, index));
            };
            let [t0, t1] = list(&m["ns"])? else {
                return Err((31, index));
            };
            let [r0, r1] = list(&m["rss"])? else {
                return Err((31, index));
            };
            let inputs = [t0, t1, r0, r1, calls, frames, rpc, frame].map(positive);
            let args = inputs.into_iter().collect::<R<Vec<_>>>()?;
            let [chosen, reached] = *kernel.apply(&args)? else {
                return Err((27, index));
            };
            let (mut trace, fragile) = if session {
                if !spec["raw"].is_null() && m["raw"] != spec["raw"][index] {
                    return Err((31, index));
                }
                trace(m, &cases["clock"])?
            } else {
                (vec![json!(["median_only", 520, 521])], 0)
            };
            let resolved = resolved_peak(m, &mut trace)?;
            let accepted = if resolved { 15 } else { 13 };
            let reported = if m.get("idle").is_some() {
                reached & accepted
            } else {
                reached
            };
            let flags = (0..4).map(|i| reported & (1 << i) != 0).collect::<Vec<_>>();
            let expected_frames = if sequence { 1 } else { count };
            if m["met"] != json!(flags) || *frames != expected_frames {
                return Err((31, index));
            }
            let scope = hash(&json!([
                refs,
                host,
                cases["clock"],
                e["checks"]["sha256"],
                e["policy"],
                mode,
                index,
                orders,
                state,
                count,
                m["pair"]
            ]));
            let mut veto = vec![];
            let mut values = vec![];
            for (key, pair) in keys()?.iter().zip(args.as_chunks::<2>().0) {
                if pair[1] > pair[0] {
                    veto.push(n(key)?);
                }
                values.push(json!([[key, mode, scope], pair]));
            }
            samples.push(Sample {
                mode,
                index,
                orders,
                state,
                chosen: chosen & accepted & !fragile,
                fragile,
                sequence: if sequence {
                    Some(purchase::Evidence::read(m, label, &refs[2])?)
                } else {
                    None
                },
                reached: reached & accepted,
                resolved,
                veto,
                values,
                reply: positive(reply)?,
                scope,
                trace,
            });
        }
    }
    let record = json!({"source":s,"artifact":zip,"host":host,"receipt":b[1],"producer":[refs,machine],
        "group":b[2][3],"links":b[2][4],"coverage":"unpaired","edges":edges,
        "observed":[[[504,1281,b[1]],p[3]],[[505,1281,b[1]],p[4]]]});
    Ok(Trials {
        samples,
        program: hash(&src),
        record,
    })
}

fn same_work(previous: &Value, current: &Value) -> bool {
    previous["raw"] == current["raw"]
        && [0, 2, 3]
            .into_iter()
            .all(|i| previous["pair"][i] == current["pair"][i])
        && [0, 2, 4]
            .into_iter()
            .all(|i| previous["size"][i] == current["size"][i])
}

fn bind_sequence(data: &[Value], groups: &mut [Trials]) -> R<()> {
    let Some(at) = data.iter().position(|g| g["batch"][2][3] == json!([25])) else {
        return Ok(());
    };
    let prior = data[..at]
        .iter()
        .position(|g| g["batch"][2][3] == json!([24]))
        .ok_or((31, at))?;
    let base = parse(order!("follow.cases"))?;
    let plan = parse(order!("sequence.cases"))?;
    let code = parse(order!("sequence"))?;
    if base["bench"] != plan["bench"]
        || code["base"]
            != json!([
                "received.follow.json",
                hex::encode(Sha256::digest(order!("follow").as_bytes()))
            ])
    {
        return Err((31, at));
    }
    let (before, after) = groups.split_at_mut(at);
    let reference = &before[prior];
    let current = &mut after[0];
    let metrics = |i: usize| &data[i]["batch"][4][0][4]["metrics"];
    for sample in &mut current.samples {
        let index = sample.index;
        let old = reference.samples.get(index).ok_or((31, index))?;
        let a = &metrics(prior)[index];
        let b = &metrics(at)[index];
        if !same_work(a, b) || old.orders != sample.orders || old.state != sample.state {
            return Err((31, index));
        }
        let edge = json!([
            25,
            index,
            "same_work",
            24,
            old.scope,
            a["size"][1],
            b["size"][1]
        ]);
        sample.trace.push(edge.clone());
        current.record["edges"]
            .as_array_mut()
            .ok_or((31, index))?
            .push(edge);
    }
    Ok(())
}

fn trials() -> R<&'static Vec<Trials>> {
    static DATA: OnceLock<R<Vec<Trials>>> = OnceLock::new();
    DATA.get_or_init(|| {
        let data = parse(include_str!("confirmation.json"))?;
        let data = list(&data)?;
        let mut groups = data.iter().map(read).collect::<R<Vec<_>>>()?;
        let ids = groups
            .iter()
            .flat_map(|g| g.samples.iter().map(|s| (s.mode, s.index)));
        if groups.is_empty() || !ids.is_sorted_by(|a, b| a < b) {
            return Err((31, 0));
        }
        bind_sequence(data, &mut groups)?;
        Ok(groups)
    })
    .as_ref()
    .map_err(|e| *e)
}

pub(super) fn records() -> R<impl Iterator<Item = &'static Value>> {
    Ok(trials()?.iter().map(|t| &t.record))
}

pub(super) fn measured(key: &Value, out: &mut Vec<Value>) -> R<()> {
    for data in trials()? {
        for item in &data.samples {
            for row in &item.values {
                if row[0][0] == *key {
                    out.push(json!([
                        row,
                        "paired",
                        data.record["source"],
                        data.record["receipt"],
                        item.index
                    ]));
                }
            }
        }
    }
    Ok(())
}

pub(crate) fn choose(args: &[Value]) -> R<Vec<Value>> {
    let ids = keys()?;
    let (primary, which) = match args {
        [] => (&ids[0], None),
        [metric] => (metric, None),
        [metric, v, i] => (metric, Some((n(v)?, n(i)?))),
        _ => return Err((27, 0)),
    };
    let bit = ids.iter().position(|k| k == primary).ok_or((27, 1))?;
    let mut rows = vec![];
    for data in trials()? {
        for s in &data.samples {
            if which.is_some_and(|k| k != (s.mode, s.index as u64)) {
                continue;
            }
            let selected = if s.chosen & (1 << bit) != 0 {
                s.mode
            } else {
                0
            };
            let mut veto = s.veto.clone();
            if (s.fragile & (1 << bit) != 0 || (*primary == 521 && !s.resolved))
                && !veto.contains(&n(primary)?)
            {
                veto.push(n(primary)?);
            }
            rows.push(json!([
                s.mode, s.index, s.orders, s.state, selected, veto, s.reached
            ]));
            if which.is_some() {
                rows.push(json!([
                    "scope",
                    s.scope,
                    s.reply,
                    data.record["source"],
                    data.program
                ]));
                for (i, v) in s.values.iter().enumerate() {
                    rows.push(json!([
                        ids[i],
                        v[1],
                        s.chosen & (1 << i) != 0,
                        s.reached & (1 << i) != 0
                    ]));
                }
                if !s.resolved {
                    rows.push(json!(["unresolved", 521, "launch_peak"]));
                }
                rows.extend_from_slice(&s.trace);
            }
        }
    }
    if rows.is_empty() {
        return Err((36, 0));
    }
    Ok(rows)
}

pub(super) fn approval(args: &[Value]) -> R<Vec<Value>> {
    static SAVED: OnceLock<Value> = OnceLock::new();
    let saved = SAVED.get_or_init(|| parse(include_str!("approved.json")).unwrap());
    let (key, raw, source) = match args {
        [key] => (
            key,
            &saved["record"],
            json!(["archive", saved["source"], saved["artifact"], saved["host"]]),
        ),
        [key, v] => (key, v, json!(["input", hash(v)])),
        _ => return Err((27, 0)),
    };
    let index = keys()?.iter().position(|k| k == key).ok_or((27, 0))?;
    let expected = &saved["record"];
    let spec = parse(order!("approved.cases"))?;
    let c = &raw["confirmation"];
    let [m] = list(&c["metrics"])? else {
        return Err((31, 0));
    };
    let mut checks = spec["expected"].clone();
    checks["revisions"] = spec["pins"].clone();
    checks["totals"] = spec["totals"].clone();
    let [wtn, zyme] = list(&raw["loaded"])? else {
        return Err((31, 0));
    };
    if raw["v"] != 26
        || raw["approval"] != 2
        || raw["source"] != spec["source"]
        || raw["base"] != spec["base"]
        || raw["scope"] != "temporary"
        || raw["external_evidence"] != 0
        || !pin(wtn, 64)
        || !pin(zyme, 64)
        || c["checks"] != checks
        || c["policy"] != hex::encode(Sha256::digest(order!("approved").as_bytes()))
        || c["cases"] != hex::encode(Sha256::digest(order!("approved.cases").as_bytes()))
        || !pin(&c["session"], 64)
        || !pin(&c["series"], 64)
        || (c["session"] == expected["confirmation"]["session"]
            && c["link"] != expected["confirmation"]["link"])
        || c["link"]
            != hash(&json!([
                c["session"],
                c["series"],
                m["pair"],
                m["size"],
                m["raw"],
                m["full"]
            ]))
        || m["size"] != spec["bytes"][0]
        || m["full"] != spec["bytes"][1]
        || m["pair"][3] != spec["pins"][2]
    {
        return Err((31, 1));
    }
    let [t0, t1] = list(&m["ns"])? else {
        return Err((31, 2));
    };
    let [r0, r1] = list(&m["rss"])? else {
        return Err((31, 2));
    };
    let [calls, frames, request, wire, _] = list(&m["size"])? else {
        return Err((31, 2));
    };
    let inputs = [t0, t1, r0, r1, calls, frames, request, wire]
        .map(positive)
        .into_iter()
        .collect::<R<Vec<_>>>()?;
    let (mut trace, fragile) = trace(m, &clock()?)?;
    let resolved = resolved_peak(m, &mut trace)?;
    if m.get("idle").is_none() {
        return Err((31, 3));
    }
    let plan = job()?;
    let product = Bank::default().product(&plan)?;
    let mut kernel = product.plan.kernel()?;
    let [selected, met] = *kernel.apply(&inputs)? else {
        return Err((31, 4));
    };
    let accepted = if resolved { 15 } else { 13 };
    let achieved = met & accepted;
    let flags = (0..4).map(|i| achieved & (1 << i) != 0).collect::<Vec<_>>();
    if m["met"] != json!(flags) {
        return Err((31, 5));
    }
    let win = selected & accepted & !fragile;
    let context = hash(&json!([
        raw["source"],
        raw["base"],
        raw["loaded"],
        c["link"],
        c["cases"],
        source,
        clock()?
    ]));
    let metrics = keys()?
        .iter()
        .enumerate()
        .map(|(i, id)| {
            json!([
                [id, 26, context],
                [inputs[2 * i], inputs[2 * i + 1]],
                flags[i],
                win & (1 << i) != 0
            ])
        })
        .collect::<Vec<_>>();
    let route = if win & (1 << index) != 0 { 26 } else { 0 };
    let mut out = vec![
        json!([26, key, route, win, achieved, resolved, fragile]),
        json!(["scope", context, c["link"], hash(&plan), false]),
        source,
    ];
    out.extend(metrics);
    out.append(&mut trace);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paired_trace_uses_the_original_side_and_requires_support_after_one_omission() {
        let raw = parse(include_str!("confirmation.json")).unwrap();
        let mut row = raw[1]["batch"][4][0][4]["metrics"][0].clone();
        let clock = clock().unwrap();
        let k = n(&clock["runs"]).unwrap() as usize;
        for wins in 0..=k {
            row["samples"][0] = Value::Array(
                (0..k)
                    .map(|i| {
                        let candidate = if i < wins { 96 } else { 97 };
                        if i % 2 == 0 {
                            json!([0, 100, candidate])
                        } else {
                            json!([1, candidate, 100])
                        }
                    })
                    .collect(),
            );
            row["ns"] = json!([100, if wins > k / 2 { 96 } else { 97 }]);
            let (rows, fragile) = trace(&row, &clock).unwrap();
            assert_eq!(rows[1][3], wins);
            let stable = (0..k).all(|drop| (wins - usize::from(drop < wins)) * 2 > k - 1);
            assert_eq!(fragile & 1 == 0, stable);
        }
        row["ns"][0] = json!(10);
        assert!(trace(&row, &clock).is_err());
        row["ns"][0] = json!(100);
        row["samples"][0][1][0] = json!(0);
        assert!(trace(&row, &clock).is_err());
    }

    #[test]
    fn launcher_peak_is_a_control_and_cannot_be_subtracted() {
        let mut result = vec![];
        let mut e = json!({"samples":[[],[[0,12,15],[1,12,14],[0,13,20]]]});
        assert!(!resolved_peak(&e, &mut result).unwrap());
        e["idle"] = json!([[0, 10, 11], [1, 8, 8], [0, 7, 9]]);
        e["above_idle"] = json!(true);
        assert!(resolved_peak(&e, &mut result).unwrap());
        e["idle"][1][2] = json!(12);
        assert!(resolved_peak(&e, &mut result).is_err());
        e["above_idle"] = json!(false);
        assert!(!resolved_peak(&e, &mut result).unwrap());
    }

    #[test]
    fn session_equivalence_preserves_inputs_results_and_ledger_across_encodings() {
        let data = parse(include_str!("confirmation.json")).unwrap();
        let metrics = |index: usize| &data[index]["batch"][4][0][4]["metrics"];
        for i in 0..2 {
            let session = &metrics(1)[i];
            let batch = &metrics(2)[i];
            assert!(same_work(session, batch));
            assert_ne!(session["pair"][1], batch["pair"][1]);
            for path in [
                "/raw", "/pair/0", "/pair/2", "/pair/3", "/size/0", "/size/2", "/size/4",
            ] {
                let mut altered = batch.clone();
                *altered.pointer_mut(path).unwrap() = Value::Null;
                assert!(!same_work(session, &altered), "{path}");
            }
        }
        let mut groups = vec![read(&data[2]).unwrap()];
        assert!(bind_sequence(&[data[2].clone()], &mut groups).is_err());
    }

    #[test]
    fn mismatched_producer_scope_or_receipt_cannot_supply_a_preference() {
        let good = parse(include_str!("confirmation.json")).unwrap()[0].take();
        assert!(read(&good).is_ok());
        for path in [
            "/source/0",
            "/batch/1",
            "/batch/2/4/0/1/0",
            "/batch/4/0/1",
            "/batch/4/0/2/2",
            "/batch/4/1/3/3",
            "/batch/4/1/4/policy",
            "/batch/4/1/4/checks/sha256",
            "/batch/4/1/4/metrics/2/ns/1",
            "/batch/4/1/4/metrics/2/met/0",
        ] {
            let mut changed = good.clone();
            *changed.pointer_mut(path).unwrap() = json!(0);
            assert!(read(&changed).is_err(), "{path}");
        }
    }
}
