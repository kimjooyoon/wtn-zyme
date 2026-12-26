use super::{OnceLock, R, Value, hash, json, list, n, pin, schema};
use crate::library::Bank;
use sha2::{Digest, Sha256};

macro_rules! order {
    ($file:literal) => {
        include_str!(concat!(
            "../../ecosystem/equivalence/order/received.",
            $file,
            ".json"
        ))
    };
}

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
        || b[2][3] != json!([22, 23])
        || b[2][4] != json!([[2, [23]], [1, [22]]])
        || b[3] != "passed"
        || list(&b[4])?.len() != 2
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
    for (offset, (spec, code)) in [(&conf, order!("confirm")), (&span, order!("span"))]
        .into_iter()
        .enumerate()
    {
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
        for (index, m) in list(&e["metrics"])?.iter().enumerate() {
            let label = &spec["bench"][index];
            let (orders, state) = if mode == 22 {
                (num, label)
            } else {
                (positive(&label[0])?, &label[1])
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
            let flags = (0..4).map(|i| reached & (1 << i) != 0).collect::<Vec<_>>();
            if m["met"] != json!(flags) || *frames != 1 {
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
                state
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
                state: state.clone(),
                chosen,
                reached,
                veto,
                values,
                reply: positive(reply)?,
                scope,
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

fn trials() -> R<&'static Trials> {
    static DATA: OnceLock<R<Trials>> = OnceLock::new();
    DATA.get_or_init(|| read(&parse(include_str!("confirmation.json"))?))
        .as_ref()
        .map_err(|e| *e)
}

pub(super) fn record() -> R<&'static Value> {
    Ok(&trials()?.record)
}

pub(super) fn measured(key: &Value, out: &mut Vec<Value>) -> R<()> {
    let data = trials()?;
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
    let data = trials()?;
    let mut rows = vec![];
    for s in &data.samples {
        if which.is_some_and(|k| k != (s.mode, s.index as u64)) {
            continue;
        }
        let selected = if s.chosen & (1 << bit) != 0 {
            s.mode
        } else {
            0
        };
        rows.push(json!([
            s.mode, s.index, s.orders, s.state, selected, s.veto, s.reached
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
        }
    }
    if rows.is_empty() {
        return Err((36, 0));
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mismatched_producer_scope_or_receipt_cannot_supply_a_preference() {
        let good = parse(include_str!("confirmation.json")).unwrap();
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
