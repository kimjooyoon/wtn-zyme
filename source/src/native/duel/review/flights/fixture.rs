use super::{Result, Value, cases, check, hash, json, market};
use std::collections::BTreeSet;

struct Datum {
    source: Value,
    query: Value,
    answer: Value,
}

fn buyer(row: &Value, rev: &str) -> Datum {
    let purchase = &row[2]["purchase"];
    let result = json!({"day":0,"revision":rev,"positions":["offered","offered","offered"],"rows":[],
        "columns":["gross","fee","net","free","earned","day"],"purchase":{
        "v":purchase["v"],"orders":3,"quote_id":purchase["quote_id"],"payment":"not_paid",
        "retry_payment":false,"content":"unchecked","submission":"unproven","funding":"unverified"}});
    Datum {
        source: json!([row[1], row[3]]),
        query: json!({"name":"receipts","arguments":row[2]}),
        answer: result,
    }
}

fn maker(host: &Value, rev: &str, op: &str) -> Result<Datum> {
    let ids = ["j0", "j1", "j2"];
    let (cost, answer) = if op == "commit_group" {
        (
            json!([{"count":1,"cost":11},{"count":2,"cost":42}]),
            json!({"columns":["gross","fee","net","free","earned","cost","margin","count","counts"],
            "day":0,"revision":rev,"who":host[1],"rows":[
                [0,0,0,0,0,11,-11,1,{"offered":1}],
                [0,0,0,0,0,42,-42,2,{"offered":2}]]}),
        )
    } else {
        (
            json!(1),
            json!({"cost":1,"count":3,"counts":{"offered":3},"day":0,"earned":0,"fee":0,"free":0,
            "gross":0,"margin":-1,"net":0,"revision":rev,"who":host[1]}),
        )
    };
    let args = json!({"ids":ids,"cost":cost,"revision":"latest","summary":true,"who":host[1]});
    let seal = hash(&serde_json::to_vec(&("zyme.recovery.1", host, op, &args))?);
    Ok(Datum {
        source: json!([[op, ids, cost], [1, op, seal, 3]]),
        query: json!({"name":"earnings","arguments":args}),
        answer,
    })
}

pub(super) struct Case {
    pub input: Vec<u8>,
    pub spec: Value,
}

impl Case {
    pub(super) fn verify(&self, v: &Value, arm: usize, [ns, rss]: [u64; 2]) -> Result<[u64; 3]> {
        let [requests, results, child] = v.as_array().ok_or("flight_report")?.as_slice() else {
            return Err("flight_report".into());
        };
        check(arm < 2 && *requests == self.spec[5][arm], "flight_calls")?;
        check(*results == self.spec[4], "flight_outcomes")?;
        let peak = child.as_u64().filter(|n| *n > 0).ok_or("flight_rss")?;
        Ok([ns, rss, peak])
    }
}

fn summary(reads: &[&Value]) -> Result<Value> {
    let bytes = serde_json::to_vec(reads)?;
    Ok(json!([reads.len(), bytes.len(), hash(&bytes)]))
}

pub(super) fn make(scenario: usize) -> Result<Case> {
    build(scenario, false)
}

pub(super) fn build(scenario: usize, restore: bool) -> Result<Case> {
    let rev = hash(&market::mixed());
    let host = json!([hash(b""), "buyer"]);
    let mut data = cases::cases(6, 211 + scenario as u64)?
        .iter()
        .step_by(3)
        .map(|v| buyer(v, &rev))
        .collect::<Vec<_>>();
    for op in ["commit_exact", "reuse_exact", "commit_group"] {
        data.push(maker(&host, &rev, op)?);
    }
    let mut foreign = BTreeSet::new();
    if scenario == 1 {
        for (other, index) in [
            (json!([hash(b"other_market"), "buyer"]), 1),
            (json!([host[0], "other"]), 6),
        ] {
            let old = &data[index];
            let mut source = old.source.clone();
            let mut args = old.query["arguments"].clone();
            if index == 6 {
                args["who"] = other[1].clone();
            }
            source[1][2] = hash(&serde_json::to_vec(&(
                "zyme.recovery.1",
                other,
                &source[0][0],
                args,
            ))?)
            .into();
            foreign.insert(data.len());
            data.push(Datum {
                source,
                query: Value::Null,
                answer: Value::Null,
            });
        }
    }
    let digest: Vec<_> = data
        .iter()
        .map(|d| serde_json::to_vec(&(&d.query, &d.answer)).map(|s| hash(&s)))
        .collect::<std::result::Result<_, _>>()?;
    let mut reviews = data.iter().map(|d| &d.source).collect::<Vec<_>>();
    let mut events = Vec::new();
    let mut outcomes = Vec::new();
    let mut requests = Vec::new();
    let mut shared = Vec::new();
    let mut seen = BTreeSet::new();
    for round in 0..16 {
        for offset in 0..data.len() {
            let i = (offset + round) % data.len();
            let d = &data[i];
            let op = &d.source[0][0];
            let cut = ["before_append", "after_append", "after_commit", "unknown"][round % 4];
            let mut observation = json!([op, cut, null]);
            let (event, valid) = match scenario {
                0 => {
                    match round / 4 {
                        1 => observation[2] = json!({"outcome":"unknown"}),
                        2 => observation[2] = json!({"status":"revision_uncertain"}),
                        3 => {
                            observation[0] = json!(if op == "buy" { "commit_exact" } else { "buy" })
                        }
                        _ => {}
                    }
                    (json!([i, observation]), round < 12)
                }
                1 => (json!([i, observation]), !foreign.contains(&i)),
                2 => {
                    observation[2] = json!({"status":"durability_uncertain"});
                    let mut bad = d.query.clone();
                    bad["arguments"]["ids"][0] = json!("unreviewed");
                    let mut actions =
                        json!([{"name":"buy"},{"name":"commit_exact"},bad,{"name":"give"}]);
                    let allow = (round + 2 * i) % 3 != 1;
                    if allow {
                        actions.as_array_mut().unwrap().push(d.query.clone());
                    }
                    (json!([i, observation, actions]), allow)
                }
                _ => return Err("flight_case".into()),
            };
            events.push(event);
            outcomes.push(valid.then_some(&digest[i]));
            if valid {
                requests.push(&d.query);
                if seen.insert(i) {
                    shared.push(&d.query);
                }
            }
        }
    }
    let invalid = json!([null, null]);
    if restore {
        events.insert(3, json!([reviews.len(), ["buy", "unknown", null]]));
        outcomes.insert(3, None);
        reviews.push(&invalid);
    }
    let input = serde_json::to_vec(&(72, (&host, &rev), &reviews, &events))?;
    check(
        input.len() <= 1 << 18 && requests.len() > shared.len() && shared.len() == 9,
        "flight_fixture",
    )?;
    let spec = json!([
        super::IDS[scenario],
        events.len(),
        input.len(),
        hash(&input),
        hash(&serde_json::to_vec(&outcomes)?),
        [summary(&requests)?, summary(&shared)?],
        rev
    ]);
    Ok(Case { input, spec })
}
