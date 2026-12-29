use super::*;
pub(in crate::native) mod join;
pub(in crate::native) mod resume;
pub(in crate::native) mod scope;
mod trial;
use trial::Trial;
use wtn_zyme::book::fused::history::{OP, OUTPUT, pick};

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/phase/events/recovery/history.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/event_history.smt2",
    include_bytes!("../../../../../../../proof/ledger/event_history.smt2"),
);
pub(crate) const LINKS: [(&str, &str); 7] = [
    ("wtn-zyme#event_pick", history::PICK_FILE),
    ("wtn-zyme#event_pick_prefix", history::PICK_FILE),
    ("wtn-zyme#wtn_event_pick", history::PICK_FILE),
    ("wtn-zyme#event_pick_costs", history::PICK_FILE),
    ("wtn-zyme#event_history", history::FILE),
    ("wtn-zyme#wtn_event_history", history::FILE),
    ("wtn-zyme#event_history_costs", history::FILE),
];
const KEY: &str = "event_history";
const DESIGN: &str = "64c45f6e9b4217551d7d2629409ee836acd4455dae3e2bf26b481730cdd3cc40";
#[cfg(test)]
mod tests;
type Point = [u64; 2];
type Pair = (usize, usize, Vec<Point>, Point);

pub(crate) const PICK_FILE: &str =
    "wtn-zyme/source/src/native/duel/phase/events/recovery/history/trial.rs";
pub(crate) const PICK_PROOF: (&str, &[u8]) = (
    "proof/ledger/event_pick.smt2",
    include_bytes!("../../../../../../../proof/ledger/event_pick.smt2"),
);

#[derive(Clone, Copy)]
pub(in crate::native) struct Series {
    op: u8,
    key: &'static str,
    proof: (&'static str, &'static [u8]),
    design: &'static str,
    slot: usize,
}
pub(in crate::native) const FULL: Series = Series {
    op: OP,
    key: KEY,
    proof: PROOF,
    design: DESIGN,
    slot: 4,
};
pub(in crate::native) const PICK: Series = Series {
    op: pick::OP,
    key: "event_pick",
    proof: PICK_PROOF,
    design: "6934106380b66b8444b9654aefbc60fc3f9426a541811f896cd7e326ba4b6315",
    slot: 5,
};

pub(in crate::native) fn slots() -> [(usize, &'static str); 4] {
    [FULL, PICK, resume::ARM, join::ARM].map(|arm| (arm.slot, arm.key))
}
pub(in crate::native) fn links() -> [(&'static str, &'static str, &'static str, &'static str); 4] {
    [
        (FULL, "wtn-zyme#event_history", FILE),
        (PICK, "wtn-zyme#event_pick", PICK_FILE),
        (resume::ARM, "wtn-zyme#event_resume", resume::FILE),
        (join::ARM, "wtn-zyme#history_join", join::FILE),
    ]
    .map(|(arm, key, file)| (arm.key, key, arm.proof.0, file))
}

pub(in crate::native::duel) fn aggregate(data: &Value, count: usize) -> Result<Vec<Row>> {
    check(
        data.as_array().is_some_and(|v| v.len() == PAIRS) && (1..=1024).contains(&count),
        "history_count",
    )?;
    let mut rows = Vec::with_capacity(PAIRS);
    for (i, p) in data.as_array().unwrap().iter().enumerate() {
        check(
            p[2].as_array().is_some_and(|v| v.len() == count),
            "history_prefixes",
        )?;
        let (index, order, points, joined): Pair = serde_json::from_value(p.clone())?;
        check(
            i == index && order == i % 2 && !joined.contains(&0),
            "history_order",
        )?;
        let mut elapsed = 0u64;
        let mut peak = 0;
        for [ns, rss] in points {
            check(ns != 0 && rss != 0, "history_missing")?;
            elapsed = elapsed.checked_add(ns).ok_or("history_sum")?;
            peak = peak.max(rss);
        }
        rows.push([i as u64, order as u64, elapsed, peak, joined[0], joined[1]]);
    }
    Ok(rows)
}

fn seal(entries: &[Value]) -> Result<String> {
    let fixed = entries
        .iter()
        .map(|r| (&r[0], &r[1], &r[2]))
        .collect::<Vec<_>>();
    Ok(hash(&serde_json::to_vec(&fixed)?))
}

pub(in crate::native::duel::phase::events) fn collect(
    arm: Series,
    a: &Audit,
    wt: &Path,
    zy: &Path,
    meter: &Path,
) -> Result<Value> {
    let mut cases = vec![];
    let mut series = vec![];
    for (i, c) in a.0.iter().enumerate() {
        let t = Trial::new(c, arm, i)?;
        check(c.views.len() == c.singles.len(), "history_oracle")?;
        let out = t.expected();
        check((1..=OUTPUT).contains(&out.len()), "history_answers")?;
        t.candidate(zy, meter, &out)
            .map_err(|e| format!("history/{i}/{e}"))?;
        cases.push(json!([t.spec(), out.len(), hash(&out), t.prep]));
        if TRIALS.contains(&i) {
            series.push(json!([i, t.pairs(wt, zy, meter, &out)?]));
        }
    }
    let anchor = seal(&cases)?;
    if anchor != arm.design {
        return Err(format!("history_design/{anchor}").into());
    }
    Ok(json!([hash(arm.proof.1), cases, series]))
}

pub(in crate::native::duel::phase::events) fn replay(
    arm: Series,
    a: &Audit,
    raw: &Value,
) -> Result<Vec<Value>> {
    let [proof, records, trials] = raw.as_array().ok_or("history_raw")?.as_slice() else {
        return Err("history_shape".into());
    };
    let cases = records.as_array().ok_or("history_records")?;
    check(
        *proof == hash(arm.proof.1)
            && cases.len() == a.0.len()
            && cases.len() == 6
            && trials.as_array().is_some_and(|r| r.len() == 2)
            && seal(cases)? == arm.design,
        "history_contract",
    )?;
    let mut rows = vec![
        json!([arm.key, "proof", arm.proof.0, proof, arm.design]),
        json!([
            arm.key,
            "contract",
            "wtn.snapshot_prefixes",
            arm.op,
            if arm.key == join::KEY {
                "saved_129_with_120"
            } else {
                "prepared_inputs"
            },
            "sum_elapsed_ns",
            "max_process_peak_B",
            "matched_ordered_rows",
            "unsigned",
            "no_ack",
            PAIRS,
            choice::LIMIT_BP
        ]),
        json!([
            arm.key,
            "fields",
            [
                "snapshot_calls",
                "prefix_B",
                "ledger_B",
                "query_B",
                if arm.key == join::KEY {
                    "saved_input_B"
                } else {
                    "frame_B"
                }
            ],
            ["min", "p50", "p95", "p99", "max", "spread_bp"]
        ]),
    ];
    for (i, (c, record)) in a.0.iter().zip(cases).enumerate() {
        let t = Trial::new(c, arm, i)?;
        check(
            record.as_array().is_some_and(|r| r.len() == 4)
                && record[0] == t.spec()
                && record[3].as_u64().is_some_and(|v| v > 0),
            "history_layout",
        )?;
        let mut item = json!([
            arm.key,
            "case",
            i,
            record[0][1],
            record[0][4],
            record[1],
            record[2],
            record[3]
        ]);
        if arm.op == pick::OP || arm.key == join::KEY {
            item.as_array_mut().unwrap().push(record[0][5].clone());
        }
        rows.push(item);
    }
    let mut results = vec![];
    for (i, id) in TRIALS.into_iter().enumerate() {
        let v = &trials[i];
        check(
            v.as_array().is_some_and(|r| r.len() == 2) && v[0] == id,
            "history_case",
        )?;
        let n = cases[id][0][4][0].as_u64().ok_or("history_width")?;
        let metrics = aggregate(&v[1], usize::try_from(n)?)?;
        let m = choice::assess(&metrics).ok_or("history_points")?;
        let part = PARTS[i];
        rows.push(json!([
            arm.key,
            part,
            id,
            format!("/ledger/raw/phase/3/{}/2/{i}/1", arm.slot)
        ]));
        for j in 0..2 {
            rows.push(json!([
                arm.key,
                part,
                arm.op,
                m["metrics"][j],
                m["baseline"][j],
                m["candidate"][j],
                m["ratio_milli"][j]
            ]));
        }
        rows.push(json!([
            arm.key,
            part,
            arm.op,
            m["eligible"],
            m["reasons"],
            m["speed_1000x"],
            m["memory_1000x"]
        ]));
        results.push(m);
    }
    rows.insert(
        0,
        json!([
            arm.key,
            "route",
            route(u64::from(arm.op), "verified_prefixes_or_hold", &results)
        ]),
    );
    Ok(rows)
}

pub(in crate::native) fn case<'a>(row: &'a Value, label: &str) -> Option<(&'a str, usize)> {
    if row[0] != label || row[1] != "case" || !crate::record::digest(&row[3]) {
        return None;
    }
    Some((row[3].as_str()?, usize::try_from(row[2].as_u64()?).ok()?))
}

pub(in crate::native) fn partition(id: usize) -> Option<&'static str> {
    TRIALS.iter().position(|&v| v == id).map(|i| PARTS[i])
}

pub(crate) fn history_query(g: &crate::Graph, label: &str, args: &[Value]) -> Option<Vec<Value>> {
    let [key] = args else { return None };
    if !crate::record::digest(key) {
        return None;
    }
    let hold = || Some(vec![json!(["hold", "unmeasured", label])]);
    let Some(rows) = g.ledger.as_ref().and_then(Value::as_array) else {
        return hold();
    };
    let mut hits = rows.iter().filter_map(|row| {
        let (ticket, id) = case(row, label)?;
        (key == ticket).then_some((row, id))
    });
    let Some((row, id)) = hits.next() else {
        return hold();
    };
    let source = rows.first()?;
    if source[0] != "source" || hits.next().is_some() {
        return None;
    }
    let next = if let Some(part) = partition(id) {
        let mut bindings = rows
            .iter()
            .filter(|r| r[0] == label && r[1] == part && r[2] == id);
        if bindings.next().is_none() || bindings.next().is_some() {
            return None;
        }
        g.paired.next(label, part)?
    } else {
        json!(["hold", "untimed", label])
    };
    Some(vec![source.clone(), row.clone(), next])
}

pub(in crate::native) fn probe(arm: Series) -> Result<Value> {
    crate::native::duel::rules::prove()?;
    let (wt, zy) = (path("WTN")?, path("ZYME_BRIDGE")?);
    let (control, a) = if matches!(arm.key, resume::KEY | join::KEY) {
        let mut log = windows::Log::default();
        let (c, _) = corpus::exercise(Some((&wt, &zy)), Some(&mut log))?;
        (c, log.recovered)
    } else {
        corpus::controls(Some((&wt, &zy)))?
    };
    let raw = collect(arm, &a, &wt, &zy, &path("ZYME_METER")?)?;
    Ok(
        json!({"control":control,"pages":replay(arm,&a,&raw)?,"raw":raw,"dispatch":false,"retry":false,"authority":[]}),
    )
}
