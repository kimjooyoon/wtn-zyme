pub(crate) mod ledger;
use super::{Index, PAIRS, Row, Value, json};
use crate::native::duel::{choice, phase};

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/columns/samples/decision.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/session_decision.smt2",
    include_bytes!("../../../../../../proof/ledger/session_decision.smt2"),
);
pub(crate) const LINKS: [(&str, &str); 1] = [("wtn-zyme#session_decision", FILE)];
const TABLES: [&str; 2] = ["event_session", "session_split"];
const PARTS: [&str; 2] = ["train", "holdout"];

pub(super) fn measure(index: &Index, table: &str, part: &str) -> Option<[Row; PAIRS]> {
    let data = &index.get(table, part)?.data;
    let mut rows = [[0; 6]; PAIRS];
    for (i, row) in rows.iter_mut().enumerate() {
        *row = data.at(i)?;
    }
    Some(rows)
}

fn stages(m: &[Value; 4]) -> Value {
    let both = [0, 2].map(|i| {
        let mut ok = Value::Object(Default::default());
        for k in ["eligible", "speed_1000x", "memory_1000x"] {
            ok[k] = json!(m[i][k] == true && m[i + 1][k] == true);
        }
        ok
    });
    phase::route(145, "144+142", &both)
}

fn reduce(index: &Index, ledger: &[Value]) -> Option<Box<[Value]>> {
    let mut scores = [const { Value::Null }; 4];
    let pages: Vec<_> = ledger
        .iter()
        .filter(|r| matches!(r[0].as_str(), Some("event_session" | "session_split")))
        .collect();
    let verify = |r: Value| pages.contains(&&r).then_some(());
    if pages.len() != 16 {
        return None;
    }
    for (i, part) in PARTS.into_iter().enumerate() {
        let a = measure(index, TABLES[0], part)?;
        let b = measure(index, TABLES[1], part)?;
        if a.iter()
            .zip(&b)
            .any(|(x, y)| x[..2] != y[..2] || x[4..] != y[4..])
        {
            return None;
        }
        for (j, rows) in [&a, &b].into_iter().enumerate() {
            let table = TABLES[j];
            let m = choice::assess(rows)?;
            let ptr = &index.get(table, part)?.ptr;
            verify(json!([
                table,
                part,
                "pairs",
                ptr,
                m["eligible"],
                m["reasons"]
            ]))?;
            for k in 0..2 {
                verify(json!([
                    table,
                    part,
                    m["metrics"][k],
                    m["baseline"][k],
                    m["candidate"][k],
                    m["ratio_milli"][k]
                ]))?;
            }
            scores[i * 2 + j] = m;
        }
    }
    let route = stages(&scores);
    let mut out = vec![
        json!(["event_session", 145, route, "no_fsync_ack"]),
        json!([
            "pairs",
            PAIRS,
            choice::LIMIT_BP,
            "ns_B_ratio_milli",
            "spread_bp"
        ]),
    ];
    for (i, table) in TABLES.into_iter().enumerate() {
        verify(json!([
            table,
            "route",
            route,
            "require_both",
            "host_grants_only"
        ]))?;
        let scope = pages.iter().find(|r| r[0] == table && r[1] == "scope")?;
        if scope[2] != ["wtn.add+snapshot", "144+142"][i]
            || scope[3] != 145
            || scope[11] != PAIRS
            || scope[12] != choice::LIMIT_BP
        {
            return None;
        }
    }
    let mut veto = None;
    for (i, m) in scores.iter().enumerate() {
        let (table, part) = (TABLES[i % 2], PARTS[i / 2]);
        if veto.is_none() && m["eligible"] == false {
            veto = Some(json!([
                "hold",
                m["reasons"][0],
                ["work", ["decide", table, part]]
            ]));
        }
        out.push(json!([
            table,
            part,
            m["eligible"],
            m["ratio_milli"],
            [m["baseline"][0][5], m["baseline"][1][5]],
            [m["candidate"][0][5], m["candidate"][1][5]]
        ]));
    }
    if let Some(v) = veto {
        out.insert(1, v);
    }
    Some(out.into_boxed_slice())
}

fn witnesses(index: &Index, table: &str, part: &str) -> Option<Vec<Value>> {
    let rows = measure(index, table, part)?;
    let m = choice::assess(&rows)?;
    let mut out = vec![
        json!(["scope", table, part, m["eligible"], m["reasons"]]),
        json!([
            "before_after",
            "min",
            "p50",
            "p95",
            "max",
            "spread_bp",
            "min_pair",
            "max_pair"
        ]),
    ];
    for (j, arm) in ["baseline", "candidate"].into_iter().enumerate() {
        for k in 0..2 {
            let stats = &m[arm][k];
            let find = |i: usize| rows.iter().position(|r| stats[i] == r[2 + 2 * j + k]);
            let (lo, hi) = (find(0)?, find(4)?);
            let unit = if k == 0 { "ns" } else { "B" };
            out.push(json!([
                j,
                unit,
                [stats[0], stats[1], stats[2], stats[4], stats[5]],
                lo,
                hi
            ]));
        }
    }
    out.push(json!(["work", ["pairs", table, part]]));
    Some(out)
}

fn origin<'a>(g: &'a crate::Graph, rows: &'a [Value]) -> Option<&'a Value> {
    let review = g.review.as_ref()?;
    let source = rows.first()?;
    if source[0] != "source"
        || source[1][0] != review.source
        || source[1][1].as_u64()? == 0
        || source[1][2].as_u64()? == 0
        || !matches!(source[2].as_str(), Some("arm64_linux" | "arm64_apple"))
        || !crate::record::digest(&source[3])
        || match (&g.report, &g.comparison) {
            (Some(report), None) => {
                let binding = &report["binding"];
                binding["graph"] != review.source
                    || binding["run"] != source[1][1]
                    || binding["attempt"] != source[1][2]
                    || !g
                        .data
                        .nodes
                        .contains(&format!("evidence/{}", review.digest))
            }
            (None, compare) => {
                let original =
                    crate::hash(format!("{}:{}", review.source, review.digest).as_bytes());
                if let Some(result) = compare {
                    let to = &result["to"];
                    to[0] != *g.repos.get("wtn-zyme")?
                        || to[1] != source[1][1]
                        || to[2] != source[1][2]
                        || g.epoch != crate::advance::comparison_epoch(&original, result).ok()?
                } else {
                    g.epoch != original
                }
            }
            (Some(_), Some(_)) => true,
        }
    {
        return None;
    }
    Some(source)
}

pub(crate) fn query(g: &crate::Graph, args: &[Value]) -> Option<Vec<Value>> {
    if ledger::handles(args) {
        return ledger::query(g, args);
    }
    let detail = match args {
        [table] if table == TABLES[0] => None,
        [table, part] if TABLES.contains(&table.as_str()?) && PARTS.contains(&part.as_str()?) => {
            Some((table.as_str()?, part.as_str()?))
        }
        _ => return None,
    };
    if let Some(pair) = &g.replica {
        return pair.decisions("ledger", Some(TABLES[0]));
    }
    let hold = || {
        Some(vec![
            json!(["hold","unmeasured","event_session",{"authority":[],"retry":false,"dispatch":false,"selected":null}]),
        ])
    };
    let (Some(review), Some(rows)) = (&g.review, g.ledger.as_ref().and_then(Value::as_array))
    else {
        return hold();
    };
    let source = origin(g, rows)?;
    let Some(card) = g.paired.1.get_or_init(|| reduce(&g.paired, rows)) else {
        return if rows.iter().any(|r| r[0] == TABLES[0] || r[0] == TABLES[1]) {
            None
        } else {
            hold()
        };
    };
    let mut out = vec![json!([
        "source",
        source[1][1],
        source[1][2],
        source[2],
        review.digest
    ])];
    if let Some((table, part)) = detail {
        out.extend(witnesses(&g.paired, table, part)?);
    } else {
        out.extend_from_slice(card);
    }
    Some(out)
}

#[cfg(test)]
mod tests;
