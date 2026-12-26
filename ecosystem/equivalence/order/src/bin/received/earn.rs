use super::{
    Frame, HOST, Kernel, Ledger, Phase, R, Scope, Value, inspect, json, length, policy, respond,
    take,
};
use std::collections::{BTreeMap, BTreeSet};

#[path = "cost.rs"]
pub(super) mod cost;

pub(super) const SPEC: &[u8] = include_bytes!("../../../received.earn.json");
pub(super) const CODE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/15"));
const BOUND: &[u8] = include_bytes!("../../../received.bound.json");

struct Call<'a> {
    id: u64,
    op: u8,
    cost: u64,
    ids: &'a [u8],
}

struct Batch<'a> {
    keys: Vec<&'a str>,
    calls: Vec<Call<'a>>,
}

pub(super) fn word(data: &mut &[u8], at: usize) -> R<u64> {
    Ok(u64::from_le_bytes(
        take(data, 8)?.try_into().map_err(|_| (27, at))?,
    ))
}

pub(super) fn dictionary<'a>(data: &mut &'a [u8]) -> R<Vec<&'a str>> {
    let count = length(data)?;
    if !(1..=256).contains(&count) {
        return Err((4, 0));
    }
    let mut keys = Vec::with_capacity(count);
    let mut unique = BTreeSet::new();
    for i in 0..count {
        let code = length(data)?;
        let legacy = code & 0x8000 != 0;
        let len = code & 0x7fff;
        if !(1..=500).contains(&len) {
            return Err((26, i));
        }
        let bytes = take(data, len)?;
        if bytes.is_ascii() == legacy {
            return Err((26, i));
        }
        let name = str::from_utf8(bytes).map_err(|_| (26, i))?;
        lines::events::name(name, 500).map_err(|_| (26, i))?;
        if !unique.insert(name) {
            return Err((26, i));
        }
        keys.push(name);
    }
    Ok(keys)
}
fn decode(mut data: &[u8], n: usize) -> R<Batch<'_>> {
    let keys = dictionary(&mut data)?;
    let count = keys.len();
    let mut used = [false; 256];
    let mut calls = Vec::with_capacity(n);
    let mut remaining = 8192usize;
    let mut ids_seen = BTreeSet::new();
    for i in 0..n {
        let id = word(&mut data, i)?;
        let op = take(&mut data, 1)?[0];
        let cost = word(&mut data, i)?;
        if !(1..1 << 53).contains(&id)
            || !ids_seen.insert(id)
            || !(3..=5).contains(&op)
            || cost > 256_000_000_000
            || (op == 5 && cost != 0)
        {
            return Err((26, i));
        }
        let m = length(&mut data)?;
        if !(1..=256).contains(&m) || m > remaining {
            return Err((4, i));
        }
        remaining -= m;
        let ids = take(&mut data, m)?;
        for &k in ids {
            let key = keys.get(k as usize).ok_or((26, i))?;
            if op == 5 && (!key.is_ascii() || key.len() > 100) {
                return Err((26, i));
            }
            used[k as usize] = true;
        }
        calls.push(Call { id, op, cost, ids });
    }
    if !data.is_empty() {
        return Err((27, n));
    }
    if let Some(i) = used[..count].iter().position(|&seen| !seen) {
        return Err((26, i));
    }
    Ok(Batch { keys, calls })
}

fn signed_margin(loss: u64, difference: u64, at: usize) -> R<i64> {
    let magnitude = i64::try_from(difference).map_err(|_| (26, at))?;
    match loss {
        0 => Ok(magnitude),
        1 => Ok(-magnitude),
        _ => Err((26, at)),
    }
}

fn phase(p: Phase) -> u64 {
    match p {
        Phase::Paid => 0,
        Phase::Offered => 2,
        Phase::Open => 4,
        Phase::Disputed => 5,
        Phase::Refuted => 6,
        Phase::Lapsed => 7,
        Phase::Cancelled => 8,
        Phase::Ignored => 9,
        Phase::Given => 10,
        Phase::Funding => 11,
    }
}

struct Account<'a> {
    ledger: &'a Ledger,
    actor: &'a str,
    labels: [String; 13],
    duplicate: String,
    kernel: Kernel<'a>,
}

impl Account<'_> {
    fn balances(&self, keys: &[&str], ids: &[u8]) -> Value {
        let mut accounts = json!({});
        for &k in ids {
            let name = keys[k as usize];
            let p = self.ledger.purse(&deals::Place::Person(name.into()));
            accounts[name] = json!({"free":p.free,"earned":p.earned});
        }
        json!({"day":self.ledger.day,"accounts":accounts})
    }

    fn result(
        &mut self,
        batch: &Batch<'_>,
        call: &Call<'_>,
        claims: &[[u64; 5]],
        at: usize,
    ) -> R<Value> {
        if call.op == 5 {
            return Ok(
                json!({"content":[],"structuredContent":self.balances(&batch.keys,call.ids)}),
            );
        }
        let mut seen = [false; 256];
        for &k in call.ids {
            if std::mem::replace(&mut seen[k as usize], true) {
                return Ok(
                    json!({"isError":true,"content":[{"type":"text","text":self.duplicate}]}),
                );
            }
        }
        let mut totals = [0u64; 8];
        let mut counts = [0usize; 13];
        let mut groups = BTreeMap::new();
        for &k in call.ids {
            let [p, assigned, mine, amount, granted] = claims[k as usize];
            let input = [
                p, assigned, mine, amount, granted, totals[1], totals[2], totals[3], totals[4],
                call.cost,
            ];
            totals.copy_from_slice(self.kernel.apply(&input)?);
            let index = usize::try_from(totals[0]).map_err(|_| (26, at))?;
            let label = self.labels.get(index).ok_or((26, at))?;
            counts[index] += 1;
            if call.op == 3 {
                groups
                    .entry(label)
                    .or_insert_with(Vec::new)
                    .push(batch.keys[k as usize]);
            }
        }
        let [_, gross, fee, free, earned, net, loss, diff] = totals;
        let margin = signed_margin(loss, diff, at)?;
        let mut data = json!({"day":self.ledger.day,"who":self.actor,"gross":gross,"fee":fee,"free":free,
            "earned":earned,"net":net,"cost":call.cost,"margin":margin});
        if call.op == 3 {
            data["ids_by_status"] = json!(groups);
        } else {
            data["count"] = call.ids.len().into();
            let mut map = json!({});
            for (i, count) in counts.into_iter().enumerate() {
                if count != 0 {
                    map[self.labels[i].as_str()] = count.into();
                }
            }
            data["counts"] = map;
        }
        Ok(json!({"content":[],"structuredContent":data}))
    }

    fn read(&mut self, batch: Batch<'_>, series: Option<cost::Series>) -> R<Vec<u8>> {
        let mut need = [false; 256];
        for call in &batch.calls {
            if call.op != 5 {
                for &k in call.ids {
                    need[k as usize] = true;
                }
            }
        }
        let mut get = self.ledger.claim_views();
        let mut claims = Vec::with_capacity(batch.keys.len());
        for (i, &name) in batch.keys.iter().enumerate() {
            let value = if need[i] { get(name) } else { None };
            let row = if let Some(c) = value {
                [
                    phase(c.phase),
                    u64::from(!c.by.is_empty()),
                    u64::from(c.by == self.actor),
                    c.amount,
                    u64::from(c.paid_free),
                ]
            } else if !name.is_ascii() {
                return Err((26, i));
            } else {
                [1, 0, 0, 0, 0]
            };
            claims.push(row);
        }
        if let Some(series) = series {
            return series.project(self.result(&batch, &batch.calls[0], &claims, 0)?);
        }
        let mut reply = Vec::new();
        for (i, call) in batch.calls.iter().enumerate() {
            respond(
                &mut reply,
                call.id,
                &self.result(&batch, call, &claims, i)?,
                i,
            )?;
        }
        Ok(reply)
    }
}

pub(super) fn verify() -> R<()> {
    for (doc, field, src) in [
        (SPEC, "scope", BOUND),
        (BOUND, "wire", inspect::SPEC),
        (inspect::SPEC, "base", super::SPEC),
        (super::SPEC, "host", HOST),
    ] {
        let entry: Value = serde_json::from_slice(doc).map_err(|_| (27, 0))?;
        if entry[field][1] != deals::hash(src) {
            return Err((31, 2));
        }
    }
    Ok(())
}

pub(super) fn run(frame: Frame<'_>, actor: &str) -> R<Vec<u8>> {
    let indices;
    let (batch, series) = if matches!(frame.version, 16 | 17) {
        indices = std::array::from_fn::<u8, 256, _>(|i| i as u8);
        let mut data = frame.data;
        let keys = dictionary(&mut data)?;
        let series = cost::Series::decode(data, frame.n, frame.version)?;
        let calls = vec![Call {
            id: series.first,
            op: 4,
            cost: series.start,
            ids: &indices[..keys.len()],
        }];
        (Batch { keys, calls }, Some(series))
    } else {
        (decode(frame.data, frame.n)?, None)
    };
    let mut spec: Value = serde_json::from_slice(SPEC).map_err(|_| (27, 0))?;
    verify()?;
    let plan = policy(&spec, CODE, 10, 8)?;
    let labels = serde_json::from_value(spec["labels"].take()).map_err(|_| (27, 0))?;
    let raw = serde_json::from_value(spec["duplicate"].take()).map_err(|_| (27, 0))?;
    let duplicate = String::from_utf8(raw).map_err(|_| (27, 0))?;
    Scope::open(true)?.paired(&frame.versions, |_, ledger| {
        Account {
            ledger,
            actor,
            labels,
            duplicate,
            kernel: plan.kernel()?,
        }
        .read(batch, series)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn booked_margin() {
        let spec: Value = serde_json::from_slice(SPEC).unwrap();
        let plan = policy(&spec, CODE, 10, 8).unwrap();
        let mut kernel = plan.kernel().unwrap();
        for p in [0u64, 1, 2, 4, 5, 6, 7, 8, 9, 10, 11] {
            for [has, mine] in [[0, 0], [1, 0], [1, 1]] {
                for amount in [
                    0u64,
                    1,
                    2,
                    19,
                    20,
                    21,
                    39,
                    40,
                    41,
                    999_999_999,
                    1_000_000_000,
                ] {
                    let net = amount - amount.div_ceil(20);
                    for part in [0, net / 2, net] {
                        let class = if p != 10 && has == 1 && mine == 0 {
                            3
                        } else {
                            p
                        };
                        let posted = class == 0;
                        let label = if posted && net == 0 { 12 } else { class };
                        let mut gross = 43u64;
                        let mut fee = 3u64;
                        let mut free = 5u64;
                        let mut earned = 35u64;
                        if posted {
                            gross += amount;
                            fee += amount - net;
                            free += part;
                            earned += net - part;
                        }
                        for cost in [0, earned - 1, earned, earned + 1, 256_000_000_000] {
                            let input = [p, has, mine, amount, part, 43, 3, 5, 35, cost];
                            let expected = [
                                label,
                                gross,
                                fee,
                                free,
                                earned,
                                gross - fee,
                                u64::from(earned < cost),
                                earned.abs_diff(cost),
                            ];
                            assert_eq!(kernel.apply(&input).unwrap(), expected);
                        }
                    }
                }
            }
        }
        assert!(
            kernel
                .apply(&[0, 1, 1, 2, 0, u64::MAX, 0, 0, 0, 0])
                .is_err()
        );
        assert!(kernel.apply(&[0, 1, 1, 2, 2, 0, 0, 0, 0, 0]).is_err());
    }
}
