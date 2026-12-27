use super::{
    GATHER_ID, PAIRS, REVIEW_ID, Result, Row, Value, check, choice, gather, hash, json, review,
};
use crate::plan::Trial;
mod spread;

pub(super) fn seal(binding: &Value, platform: &str, raw: &Value) -> Result<String> {
    check(
        raw.get("epochs").is_none() || raw.get("fused").is_some(),
        "epochs_parent",
    )?;
    check(
        raw.get("scatter").is_none() || raw.get("scale").is_some(),
        "scatter_parent",
    )?;
    check(
        raw.get("scale").is_none() || raw.get("close").is_some(),
        "scale_parent",
    )?;
    let prior = hash(&serde_json::to_vec(&(
        "zyme.trial.1",
        binding,
        platform,
        &raw["bins"],
        &raw["meter"],
        &raw["review"],
        &raw["paired"],
        &raw["gather"],
        &raw["samples"],
        &raw["winners"],
        &raw["rejected"],
    ))?);
    let Some(f) = raw.get("flights") else {
        check(raw.get("close").is_none(), "close_parent")?;
        return Ok(prior);
    };
    let v2 = hash(&serde_json::to_vec(&("zyme.trial.2", prior, f))?);
    let Some(c) = raw.get("close") else {
        return Ok(v2);
    };
    let v3 = hash(&serde_json::to_vec(&("zyme.trial.3", v2, c))?);
    let Some(s) = raw.get("scale") else {
        return Ok(v3);
    };
    let v4 = hash(&serde_json::to_vec(&("zyme.trial.4", v3, s))?);
    let v5 = match raw.get("scatter") {
        Some(p) => hash(&serde_json::to_vec(&("zyme.trial.5", v4, p))?),
        None => return Ok(v4),
    };
    let Some(p) = raw.get("fused") else {
        return Ok(v5);
    };
    let v6 = hash(&serde_json::to_vec(&("zyme.trial.6", v5, p))?);
    match raw.get("epochs") {
        Some(series) => Ok(hash(&serde_json::to_vec(&("zyme.trial.7", v6, series))?)),
        None => Ok(v6),
    }
}

struct Episode {
    id: &'static str,
    test: &'static str,
    references: [&'static str; 2],
    measurement: (&'static str, u64, &'static str),
    work: [Value; 3],
    calls: [u64; 2],
    bytes: u64,
    pairs: Vec<Row>,
    blocked: Vec<Value>,
}

impl Episode {
    fn trial(self, platform: &Value, locate: bool) -> Result<Trial> {
        let [fixture, oracle, scope] = self.work;
        let task = json!([
            fixture,
            oracle,
            hash(&serde_json::to_vec(&scope)?),
            platform,
            "warm"
        ]);
        let (metric, measured, unit) = self.measurement;
        let summary = choice::assess(&self.pairs).ok_or("trial_summary")?;
        let range = locate
            .then(|| spread::locate(self.id, &self.pairs, &summary))
            .transpose()?;
        let mut rows = Vec::with_capacity(PAIRS);
        for [i, order, a, b, c, d] in self.pairs {
            rows.push(json!([
                i,
                order,
                measured,
                [self.calls[0], self.bytes, a, b, 0],
                [self.calls[1], self.bytes, c, d, 0]
            ]));
        }
        let batch = json!([
            self.id,
            self.test,
            self.references,
            task,
            task,
            metric,
            unit,
            rows
        ]);
        let profile =
            |arm: &str| json!([summary[arm][0][1], summary[arm][0][2], summary[arm][1][4]]);
        let mut detail = json!({"scope":scope,"p50_ns_p95_ns_max_B":[profile("baseline"),profile("candidate")],
                "ratio_floor_milli":summary["ratio_milli"],
                "1000x":[summary["speed_1000x"],summary["memory_1000x"]]});
        if let Some(range) = range {
            detail["spread"] = range;
        }
        Ok(Trial {
            batch,
            blocked: self.blocked,
            detail,
        })
    }
}

fn u(n: &Value) -> Result<u64> {
    n.as_u64().filter(|v| *v > 0).ok_or("trial_count".into())
}

fn recovery(raw: &Value) -> Result<Episode> {
    let trace = &raw["paired"];
    let pairs = review::paired::replay(trace)?;
    let descriptor = &trace[0];
    let scope = if let Some(table) = trace.get(3) {
        json!([
            "receipts",
            "all_vs_table",
            "cold_process",
            "max_process_rss",
            raw["review"]["ledger"],
            table
        ])
    } else {
        json!([
            "receipts",
            "all_vs_screened",
            "cold_process",
            "max_process_rss",
            raw["review"]["ledger"]
        ])
    };
    check(
        raw["review"]["retry_payment"] == false && raw["review"]["dispatch"] == false,
        "trial_payment",
    )?;
    Ok(Episode {
        id: REVIEW_ID,
        test: "wtn-zyme/tests/capabilities/reconnect.rs",
        references: ["wtn#reconcile", "wtn#purchase_receipts"],
        measurement: ("repeated_payment", 0, "writes"),
        work: [descriptor[1].clone(), descriptor[2].clone(), scope],
        calls: [u(&descriptor[0][0])?, u(&descriptor[0][1])?],
        bytes: u(&trace[1])?,
        pairs,
        blocked: Vec::new(),
    })
}

fn add(a: u64, b: u64) -> Result<u64> {
    a.checked_add(b).ok_or("trial_overflow".into())
}

fn join(a: &[Row], b: &[Row]) -> Result<Vec<Row>> {
    check(a.len() == PAIRS && b.len() == PAIRS, "trial_count")?;
    a.iter()
        .zip(b)
        .map(|(l, r)| {
            check(l[..2] == r[..2], "trial_order")?;
            Ok([
                l[0],
                l[1],
                add(l[2], r[2])?,
                l[3].max(r[3]),
                add(l[4], r[4])?,
                l[5].max(r[5]),
            ])
        })
        .collect()
}

fn projection(raw: &Value) -> Result<Episode> {
    let series = &raw["gather"]["rows"];
    let (first, last) = (&series[2], &series[3]);
    let (a, b) = (&first[1], &last[1]);
    check(
        first[0] == "active"
            && last[0] == "active"
            && a[0] == b[0]
            && a[2] == b[2]
            && a[4] != b[4]
            && a[5] != b[5],
        "trial_heads",
    )?;
    let [_, before] = gather::split(&first[2])?;
    let [_, after] = gather::split(&last[2])?;
    let mut blocked = Vec::new();
    for (index, pairs) in [&before, &after].into_iter().enumerate() {
        let measure = choice::assess(pairs).ok_or("trial_head")?;
        if measure["eligible"] != true {
            blocked.push(json!([index, measure["reasons"]]));
        }
    }
    let fixture = hash(&serde_json::to_vec(&(&a[5], &b[5], &a[2]))?);
    let oracle = hash(&serde_json::to_vec(&(&a[4], &b[4]))?);
    Ok(Episode {
        id: GATHER_ID,
        test: "wtn-zyme/tests/capabilities/refine.rs",
        references: ["deals#committed", "deals#replay_ledger_round"],
        measurement: ("read_coverage", 10000, "bp"),
        work: [
            fixture.into(),
            oracle.into(),
            json!([
                "snapshot",
                75,
                "active_heads",
                "sum_ns",
                "max_process_rss",
                add(u(&a[0])?, u(&b[0])?)?
            ]),
        ],
        calls: [2, 2],
        bytes: add(u(&a[1])?, u(&b[1])?)?,
        pairs: join(&before, &after)?,
        blocked,
    })
}

pub(super) fn extract(receipt: &Value) -> Result<Vec<Trial>> {
    let raw = &receipt["raw"];
    if raw.get("paired").is_none() {
        return Ok(Vec::new());
    }
    let mut episodes = vec![recovery(raw)?, projection(raw)?];
    if let Some(f) = raw.get("flights") {
        for (i, pairs) in review::flights::verify(f)?.into_iter().enumerate() {
            let s = &f[1][i][0];
            episodes.push(Episode {
                id: super::FLIGHT_IDS[i],
                test: "wtn-zyme/tests/capabilities/flights.rs",
                references: ["wtn#reconcile", "wtn#purchase_receipts"],
                measurement: ("uncertain_retry", 0, "actions"),
                work: [
                    s[3].clone(),
                    s[4].clone(),
                    json!([
                        72,
                        "scalar_vs_grouped",
                        "WTN.receipts+earnings",
                        s[1],
                        "max_process_rss",
                        s[6]
                    ]),
                ],
                calls: [u(&s[5][0][0])?, u(&s[5][1][0])?],
                bytes: u(&s[2])?,
                pairs,
                blocked: Vec::new(),
            });
        }
    }
    if let Some(f) = raw.get("close") {
        for (i, pairs) in review::close::verify(f)?.into_iter().enumerate() {
            let s = &f[1][i][0];
            episodes.push(Episode {
                id: super::CLOSE_IDS[i],
                test: "wtn-zyme/tests/capabilities/reconcile.rs",
                references: ["wtn#reconcile", "wtn#purchase_receipts"],
                measurement: match i {
                    1 | 2 => ("wrong_amount", 0, "units"),
                    5 => ("replay_ledger_diff", 0, "B"),
                    _ => ("repeated_payment", 0, "writes"),
                },
                work: [
                    s[3].clone(),
                    s[4].clone(),
                    json!([
                        73,
                        "scalar_vs_grouped",
                        "WTN.receipts",
                        s[1],
                        "max_process_rss",
                        s[6],
                        "page_digest",
                        s[7],
                        "held",
                        s[8],
                        "passes",
                        s[9],
                        "rejected_offsets",
                        s[10]
                    ]),
                ],
                calls: [u(&s[5][0][0])?, u(&s[5][1][0])?],
                bytes: u(&s[2])?,
                pairs,
                blocked: Vec::new(),
            });
        }
    }
    if let Some(f) = raw.get("epochs") {
        for (i, (id, pairs)) in super::epoch_ids()
            .zip(super::epochs::verify(f)?)
            .enumerate()
        {
            let s = &f[2][i][0];
            let metric = match s[1].as_u64() {
                Some(960 | 969) => ("parallel_readers", u(&s[8])?, "workers"),
                _ => ("torn_snapshot", 0, "reads"),
            };
            episodes.push(Episode {
                id,
                test: "wtn-zyme/tests/capabilities/isolate.rs",
                references: ["lines#snapshot", "wtn#reads"],
                measurement: metric,
                work: [
                    s[3].clone(),
                    s[4].clone(),
                    json!([
                        105,
                        s[1],
                        "WTN.snapshot+scalar",
                        "103+epoch_batch",
                        "one_live_read_and_plan_calls",
                        "max_process_rss",
                        s[6],
                        s[7],
                        f[0],
                        f[1]
                    ]),
                ],
                calls: [u(&s[5][0])?, u(&s[5][1])?],
                bytes: u(&s[2])?,
                pairs,
                blocked: Vec::new(),
            });
        }
    }
    episodes
        .into_iter()
        .map(|e| e.trial(&receipt["platform"], raw.get("close").is_some()))
        .collect()
}

#[test]
fn paired_head_totals_cannot_mask_reordering_or_wrap() -> Result<()> {
    let a = vec![[0, 0, 12, 41, 6, 21]; PAIRS];
    let mut b = vec![[0, 0, 31, 17, 11, 32]; PAIRS];
    assert_eq!(join(&a, &b)?[0], [0, 0, 43, 41, 17, 32]);
    b[5][1] = 1;
    assert!(join(&a, &b).is_err());
    b[5][1] = 0;
    b[5][4] = u64::MAX;
    assert!(join(&a, &b).is_err());
    Ok(())
}

#[test]
fn execution_identity_covers_both_series_and_binaries() -> Result<()> {
    let raw = json!({"bins":[1,2],"meter":3,"paired":4,"gather":5,"review":6,"samples":7});
    let binding = json!([[8, 9, 10, 11]]);
    let expected = seal(&binding, "arm64_apple", &raw)?;
    let mut joined = raw.clone();
    joined["close"] = json!([12]);
    assert!(seal(&binding, "arm64_apple", &joined).is_err());
    joined["flights"] = json!([14]);
    let current = seal(&binding, "arm64_apple", &joined)?;
    assert_ne!(current, expected);
    for field in ["close", "flights", "gather", "paired"] {
        let mut changed = joined.clone();
        changed[field] = json!([]);
        assert_ne!(seal(&binding, "arm64_apple", &changed)?, current);
    }
    assert_ne!(expected, seal(&binding, "arm64_linux", &raw)?);
    assert_ne!(expected, seal(&json!([]), "arm64_apple", &raw)?);
    for path in [
        "/bins/0", "/bins/1", "/meter", "/paired", "/gather", "/review", "/samples",
    ] {
        let mut bad = raw.clone();
        *bad.pointer_mut(path).unwrap() = json!(0);
        assert_ne!(expected, seal(&binding, "arm64_apple", &bad)?);
    }
    Ok(())
}
