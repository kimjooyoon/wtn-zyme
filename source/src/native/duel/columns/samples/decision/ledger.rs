use super::{Index, PAIRS, PARTS, Row, Value, choice, json, measure, origin, phase};
use crate::{Graph, hash};
use phase::events::recovery::history;

mod binding;
#[cfg(test)]
mod tests;
pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/columns/samples/decision/ledger.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/ledger_decision.smt2",
    include_bytes!("../../../../../../../proof/ledger/ledger_decision.smt2"),
);
pub(crate) const LINKS: [(&str, &str); 1] = [("wtn-zyme#ledger_decision", FILE)];
pub(crate) const PATHS: [&str; 6] = [
    "src/book/decision.rs",
    "source/src/native/duel/columns/samples/decision/ledger.rs",
    "source/src/native/duel/columns/samples/decision/ledger/binding.rs",
    "source/src/native/duel/columns/samples/decision/ledger/tests.rs",
    "source/src/native/duel/columns/samples/tests.rs",
    PROOF.0,
];
use wtn_zyme::book::decision::{READ, Spec, TABLES};

struct Card {
    spec: Spec,
    pass: bool,
    thousand: [bool; 2],
    parts: [Part; 2],
}
struct Part {
    stamp: String,
    identity: String,
    ratio: [u64; 2],
    why: Option<Witness>,
}
struct Witness {
    reason: String,
    points: Box<[[u64; 3]]>,
    peer: bool,
}

pub(crate) struct Book {
    source: Value,
    cards: Box<[Card]>,
}

impl Book {
    pub(crate) fn build(index: &Index, ledger: &Value, events: &Value) -> Option<Box<Self>> {
        let pages = ledger.as_array()?;
        let source = pages.first()?;
        if source[0] != "source" {
            return None;
        }
        let cards = TABLES
            .map(|spec| Card::build(index, events, pages, spec))
            .into_iter()
            .collect::<Option<Box<[_]>>>()?;
        Some(Box::new(Self {
            source: source.clone(),
            cards,
        }))
    }
}

pub(crate) fn repetition<'a>(g: &'a Graph, table: &str, part: usize) -> Option<(&'a str, bool)> {
    let book = g.paired.2.as_ref()?;
    let source = g.ledger.as_ref()?.as_array()?;
    if origin(g, source)? != &book.source {
        return None;
    }
    let c = book.cards.iter().find(|c| c.spec.0 == table)?;
    let member = c.parts.get(part)?;
    Some((&member.identity, member.why.is_none()))
}

pub(crate) use binding::contrast;

impl Card {
    fn build(index: &Index, events: &Value, pages: &[Value], spec: Spec) -> Option<Self> {
        let (name, op, _, base, _) = spec;
        let mut scores = [Value::Null, Value::Null];
        let mut parts = Vec::with_capacity(2);
        for (i, part) in PARTS.iter().enumerate() {
            let rows = measure(index, name, part)?;
            let mut m = choice::assess(&rows)?;
            let mut why = Witness::first(&rows, &m, false)?;
            let peer = if name == "event_program" {
                let previous = measure(index, "event_windows", part)?;
                let contrast = binding::contrast(&previous, &rows)?;
                let legacy = choice::assess(&contrast)?;
                if !binding::no_loss(&legacy)? {
                    m["eligible"] = json!(false);
                    if why.is_none() {
                        why = Witness::first(&contrast, &legacy, true)?;
                    }
                }
                Some(legacy)
            } else {
                None
            };
            if why.is_none() != m["eligible"].as_bool()? {
                return None;
            }
            let ptr = &index.get(name, part)?.ptr;
            let (identity, stamp) = binding::check(spec, i, events, pages, ptr, &m, peer.as_ref())?;
            parts.push(Part {
                identity,
                stamp,
                why,
                ratio: serde_json::from_value(m["ratio_milli"].clone()).ok()?,
            });
            scores[i] = m;
        }
        let [a, b] = parts.try_into().ok()?;
        if a.stamp == b.stamp {
            return None;
        }
        let route = phase::route(op, base, &scores);
        let mut found = pages.iter().filter(|v| v[0] == name && v[1] == "route");
        if found.next()?[2] != route || found.next().is_some() {
            return None;
        }
        Some(Self {
            spec,
            pass: route["selected"] == op,
            thousand: [
                route["speed_1000x"].as_bool()?,
                route["memory_1000x"].as_bool()?,
            ],
            parts: [a, b],
        })
    }
    fn stop(&self) -> Option<(usize, &Witness)> {
        self.parts
            .iter()
            .enumerate()
            .find_map(|(i, p)| p.why.as_ref().map(|w| (i, w)))
    }
    fn card(&self, case: Option<usize>) -> Vec<Value> {
        let (table, op, _, base, host) = self.spec;
        let mut rows = vec![
            json!(["decision",table,op,base,{"subject":host,"selected":self.pass.then_some(op),"dispatch":false,"authority":[],"promote":false,"retry":false,"speed_1000x":self.thousand[0],"memory_1000x":self.thousand[1]}]),
        ];
        if let Some((i, w)) = self.stop() {
            rows.push(json!([
                "hold",
                w.reason,
                ["work", ["decide", table, PARTS[i]]]
            ]));
        }
        rows.push(json!([
            "measured_only",
            if base == READ {
                "read"
            } else {
                "before_submission"
            },
            PAIRS,
            choice::LIMIT_BP,
            "min_max_milli_ns_B"
        ]));
        for (i, p) in self.parts.iter().enumerate() {
            if case.is_none_or(|k| k == i) {
                rows.push(json!([PARTS[i], p.stamp, p.why.is_none(), p.ratio]));
            }
        }
        rows
    }
}

impl Witness {
    fn first(rows: &[Row; PAIRS], m: &Value, peer: bool) -> Option<Option<Self>> {
        let Some(reason) = m["reasons"].as_array()?.first() else {
            return Some(None);
        };
        let reason = reason.as_str()?;
        let (lo, hi) = match reason {
            "baseline_elapsed_ns_spread" => (2, 2),
            "baseline_peak_bytes_spread" => (3, 3),
            "candidate_elapsed_ns_spread" => (4, 4),
            "candidate_peak_bytes_spread" => (5, 5),
            "elapsed_ns_regression" => (2, 4),
            "peak_bytes_regression" => (3, 5),
            "no_drop_gt_3pct" => (2, 4),
            _ => return None,
        };
        let pair = |lo: usize, hi: usize| {
            let min = (0..PAIRS).min_by_key(|&i| rows[i][lo])?;
            let max = (0..PAIRS).min_by_key(|&i| std::cmp::Reverse(rows[i][hi]))?;
            Some([
                [lo as u64, min as u64, rows[min][lo]],
                [hi as u64, max as u64, rows[max][hi]],
            ])
        };
        let p = pair(lo, hi)?;
        let points: Box<[[u64; 3]]> = if reason == "no_drop_gt_3pct" {
            let q = pair(3, 5)?;
            Box::new([p[0], p[1], q[0], q[1]])
        } else {
            Box::new(p)
        };
        Some(Some(Self {
            reason: reason.into(),
            points,
            peer,
        }))
    }
}

pub(super) fn handles(args: &[Value]) -> bool {
    matches!(args.first(),Some(k) if k=="ledger"||TABLES.iter().any(|t|k==t.0))
}
fn held(reason: &str) -> Option<Vec<Value>> {
    Some(vec![
        json!(["hold",reason,{"dispatch":false,"retry":false,"authority":[],"selected":null,"promote":false}]),
    ])
}
pub(super) fn query(g: &Graph, args: &[Value]) -> Option<Vec<Value>> {
    let [key, tail @ ..] = args else { return None };
    let table = key.as_str()?;
    let arg = match tail {
        [] => None,
        [v] if crate::record::digest(v) || (table != "ledger" && PARTS.contains(&v.as_str()?)) => {
            Some(v.as_str()?)
        }
        _ => return None,
    };
    let Some(book) = g.paired.2.as_ref() else {
        return held("unmeasured");
    };
    let source = origin(g, g.ledger.as_ref()?.as_array()?)?;
    if source != &book.source {
        return None;
    }
    let mut out = vec![json!([
        "source",
        source[1][1],
        source[1][2],
        source[2],
        g.review.as_ref()?.digest
    ])];
    if table == "ledger" && arg.is_none() {
        if let Some(pair) = &g.replica {
            return pair.decisions("ledger", None);
        }
        out.push(json!([
            "read_only",
            "before_submission",
            "no_retry",
            "no_dispatch"
        ]));
        for c in &book.cards {
            out.push(json!([
                c.spec.0,
                c.spec.1,
                c.stop().map(|(i, _)| PARTS[i]).unwrap_or("validated"),
                ["work", ["decide", c.spec.0]]
            ]));
        }
        return Some(out);
    }
    let part = PARTS.iter().position(|p| Some(*p) == arg);
    let stamp = arg.filter(|_| part.is_none());
    let mut matches = book.cards.iter().filter(|c| {
        (table == "ledger" || table == c.spec.0)
            && stamp.is_none_or(|s| c.parts.iter().any(|p| s == p.stamp))
    });
    let Some(c) = matches.next() else {
        return held("unmeasured");
    };
    if matches.next().is_some() {
        return None;
    }
    if let Some(pair) = &g.replica {
        return pair.decisions("ledger", Some(c.spec.0));
    }
    if let Some(k) = part {
        let p = &c.parts[k];
        out.push(json!([
            "evidence",
            table,
            PARTS[k],
            p.stamp,
            p.why.is_none()
        ]));
        if let Some(w) = &p.why {
            out.push(json!([
                "veto",
                w.reason,
                if w.peer { "event_windows" } else { c.spec.3 },
                "column_pair_value",
                w.points
            ]));
            for &[column, id, _] in &w.points {
                let t = if w.peer && column < 4 {
                    "event_windows"
                } else {
                    table
                };
                let link = json!(["work", ["pairs", t, PARTS[k], id]]);
                if !out.contains(&link) {
                    out.push(link);
                }
            }
        }
        out.push(json!(["reference", c.spec.3]));
        out.extend(super::witnesses(&g.paired, table, PARTS[k])?);
    } else {
        let exact = stamp.and_then(|s| c.parts.iter().position(|p| p.stamp == s));
        out.extend(c.card(exact));
    }
    Some(out)
}
