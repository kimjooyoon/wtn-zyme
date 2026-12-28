use super::*;
use std::time::Instant;
use wtn_zyme::book::fused::history::{OP, OUTPUT, WIRE};

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/phase/events/recovery/history.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/event_history.smt2",
    include_bytes!("../../../../../../../proof/ledger/event_history.smt2"),
);
const KEY: &str = "event_history";
const DESIGN: &str = "64c45f6e9b4217551d7d2629409ee836acd4455dae3e2bf26b481730cdd3cc40";
#[cfg(test)]
mod tests;
type Point = [u64; 2];
type Pair = (usize, usize, Vec<Point>, Point);

struct Trial<'a> {
    case: &'a Case,
    ends: Vec<usize>,
    query: Vec<u8>,
    frame: Vec<u8>,
    prep: u64,
}

impl<'a> Trial<'a> {
    fn new(case: &'a Case) -> Result<Self> {
        let n = case.singles.len();
        let plan: Value = serde_json::from_slice(&case.joined.plan)?;
        let ends = (0..n)
            .map(|i| {
                let row = &plan[2][i];
                let start = row[0].as_u64().ok_or("history_start")?;
                let len = row[1].as_u64().ok_or("history_len")?;
                Ok(usize::try_from(
                    start.checked_add(len).ok_or("history_offset")?,
                )?)
            })
            .collect::<Result<Vec<_>>>()?;
        check(ends.last() == Some(&case.ledger.len()), "history_extent")?;
        let query = QUERIES
            .map(|q| format!("{q} c8 c7 c6 c5 c4 c3 c2 c1 c0\n"))
            .join("")
            .into_bytes();
        let mut a = Agent::open(None).map_err(|_| "history_agent")?;
        let request = json!([
            64,
            OP,
            [64, 117, case.joined.key, plan, false],
            [7, [[8, -1, 9, 1]]],
            2 * WIRE
        ]);
        let start = Instant::now();
        let v = a.request(&request).map_err(|_| "history_compile")?;
        let frame = hex::decode(v[4].as_str().ok_or("history_wire")?)?;
        let prep = start.elapsed().as_nanos().try_into()?;
        check(
            v == json!([
                64,
                OP,
                case.joined.key,
                [n, 9 * n, 7, [0, 8], frame.len()],
                v[4],
                false
            ]),
            "history_output",
        )?;
        Ok(Self {
            case,
            ends,
            query,
            frame,
            prep,
        })
    }

    fn spec(&self) -> Value {
        json!([
            hash(&self.case.ledger),
            self.case.joined.key,
            hash(&self.query),
            hash(&self.frame),
            [
                self.ends.len(),
                self.ends.iter().sum::<usize>(),
                self.case.ledger.len(),
                self.query.len() * self.ends.len(),
                self.frame.len()
            ]
        ])
    }

    fn candidate(&self, zy: &Path, meter: &Path, out: &[u8]) -> Result<Point> {
        let dir = launch::fresh(&self.case.ledger)?;
        let mut cmd = Command::new(meter);
        cmd.arg(zy)
            .arg(OP.to_string())
            .arg(&dir.0)
            .arg(&self.case.joined.key)
            .arg(hash(&self.case.ledger))
            .arg(self.case.ledger.len().to_string())
            .arg(out.len().to_string())
            .args(["7", "0", "8"]);
        let result = launch::isolated(cmd, &dir.0, &self.frame, out.len())?;
        check(result.stdout == out, "history_candidate")?;
        launch::image(&dir.0, &self.case.ledger)?;
        Ok(result.costs)
    }

    fn original(&self, wt: &Path) -> Result<Vec<Point>> {
        let mut costs = vec![];
        for (&end, want) in self.ends.iter().zip(&self.case.views) {
            let prefix = &self.case.ledger[..end];
            let d = launch::fresh(prefix)?;
            let out = launch::measured(wt, 1, &d.0, &self.query, want.len())?;
            check(out.stdout == *want, "history_reference")?;
            launch::image(&d.0, prefix)?;
            costs.push(out.costs);
        }
        Ok(costs)
    }

    fn pairs(&self, wt: &Path, zy: &Path, meter: &Path, want: &[u8]) -> Result<Vec<Pair>> {
        let mut pairs = vec![];
        for i in 0..WARM + PAIRS {
            let order = (i + WARM) % 2;
            let (base, new) = if order == 0 {
                (self.original(wt)?, self.candidate(zy, meter, want)?)
            } else {
                let row = self.candidate(zy, meter, want)?;
                (self.original(wt)?, row)
            };
            if i >= WARM {
                pairs.push((i - WARM, order, base, new))
            }
        }
        Ok(pairs)
    }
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
    a: &Audit,
    wt: &Path,
    zy: &Path,
    meter: &Path,
) -> Result<Value> {
    let mut cases = vec![];
    let mut series = vec![];
    for (i, c) in a.0.iter().enumerate() {
        let t = Trial::new(c)?;
        let out = c.views.concat();
        check(
            c.views.len() == c.singles.len() && (1..=OUTPUT).contains(&out.len()),
            "history_answers",
        )?;
        t.candidate(zy, meter, &out)
            .map_err(|e| format!("history/{i}/{e}"))?;
        cases.push(json!([t.spec(), out.len(), hash(&out), t.prep]));
        if TRIALS.contains(&i) {
            series.push(json!([i, t.pairs(wt, zy, meter, &out)?]));
        }
    }
    let anchor = seal(&cases)?;
    if anchor != DESIGN {
        return Err(format!("history_design/{anchor}").into());
    }
    Ok(json!([hash(PROOF.1), cases, series]))
}

pub(in crate::native::duel::phase::events) fn replay(a: &Audit, raw: &Value) -> Result<Vec<Value>> {
    let [proof, records, trials] = raw.as_array().ok_or("history_raw")?.as_slice() else {
        return Err("history_shape".into());
    };
    let cases = records.as_array().ok_or("history_records")?;
    check(
        *proof == hash(PROOF.1)
            && cases.len() == a.0.len()
            && cases.len() == 6
            && trials.as_array().is_some_and(|r| r.len() == 2)
            && seal(cases)? == DESIGN,
        "history_contract",
    )?;
    let mut rows = vec![
        json!([KEY, "proof", PROOF.0, proof, DESIGN]),
        json!([
            KEY,
            "contract",
            "wtn.snapshot_prefixes",
            OP,
            "prepared_inputs",
            "sum_elapsed_ns",
            "max_process_peak_B",
            "matched_ordered_rows",
            "unsigned",
            "no_ack",
            PAIRS,
            choice::LIMIT_BP
        ]),
        json!([
            KEY,
            "fields",
            [
                "snapshot_calls",
                "prefix_B",
                "ledger_B",
                "query_B",
                "frame_B"
            ],
            ["min", "p50", "p95", "p99", "max", "spread_bp"]
        ]),
    ];
    for (i, (c, record)) in a.0.iter().zip(cases).enumerate() {
        let t = Trial::new(c)?;
        check(
            record.as_array().is_some_and(|r| r.len() == 4)
                && record[0] == t.spec()
                && record[3].as_u64().is_some_and(|v| v > 0),
            "history_layout",
        )?;
        rows.push(json!([
            KEY,
            "case",
            i,
            record[0][1],
            record[0][4],
            record[1],
            record[2],
            record[3]
        ]));
    }
    let mut results = vec![];
    for (i, id) in TRIALS.into_iter().enumerate() {
        let v = &trials[i];
        check(
            v.as_array().is_some_and(|r| r.len() == 2) && v[0] == id,
            "history_case",
        )?;
        let metrics = aggregate(&v[1], a.0[id].singles.len())?;
        let m = choice::assess(&metrics).ok_or("history_points")?;
        let part = PARTS[i];
        rows.push(json!([
            KEY,
            part,
            id,
            format!("/ledger/raw/phase/3/4/2/{i}/1")
        ]));
        for j in 0..2 {
            rows.push(json!([
                KEY,
                part,
                OP,
                m["metrics"][j],
                m["baseline"][j],
                m["candidate"][j],
                m["ratio_milli"][j]
            ]));
        }
        rows.push(json!([
            KEY,
            part,
            OP,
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
            KEY,
            "route",
            route(u64::from(OP), "verified_prefixes_or_hold", &results)
        ]),
    );
    Ok(rows)
}

pub(in crate::native) fn case(row: &Value) -> Option<(&str, usize)> {
    if row[0] != KEY || row[1] != "case" || !crate::record::digest(&row[3]) {
        return None;
    }
    Some((row[3].as_str()?, usize::try_from(row[2].as_u64()?).ok()?))
}

pub(in crate::native) fn partition(id: usize) -> Option<&'static str> {
    TRIALS.iter().position(|&v| v == id).map(|i| PARTS[i])
}

pub(crate) fn history_query(g: &crate::Graph, args: &[Value]) -> Option<Vec<Value>> {
    let [key] = args else { return None };
    if !crate::record::digest(key) {
        return None;
    }
    let hold = || Some(vec![json!(["hold", "unmeasured", KEY])]);
    let Some(rows) = g.ledger.as_ref().and_then(Value::as_array) else {
        return hold();
    };
    let mut hits = rows.iter().filter_map(|row| {
        let (ticket, id) = case(row)?;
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
            .filter(|r| r[0] == KEY && r[1] == part && r[2] == id);
        if bindings.next().is_none() || bindings.next().is_some() {
            return None;
        }
        g.paired.next(KEY, part)?
    } else {
        json!(["hold", "untimed", KEY])
    };
    Some(vec![source.clone(), row.clone(), next])
}

pub(in crate::native) fn probe() -> Result<Value> {
    crate::native::duel::rules::prove()?;
    let (wt, zy) = (path("WTN")?, path("ZYME_BRIDGE")?);
    let (control, a) = corpus::controls(Some((&wt, &zy)))?;
    let raw = collect(&a, &wt, &zy, &path("ZYME_METER")?)?;
    Ok(
        json!({"control":control,"pages":replay(&a,&raw)?,"raw":raw,"dispatch":false,"retry":false,"authority":[]}),
    )
}
