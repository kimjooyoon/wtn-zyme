use super::{
    Compared, Graph, Index, Result, Value,
    cards::{Card, Cards},
    json, require,
    score::{self, Pair},
};
use crate::native::duel::assess_single;
use wtn_zyme::book::phase::QUERIES;

pub(crate) const FILE: &str = "wtn-zyme/source/src/advance/repeat/read.rs";
pub(super) const TEST: &str = "wtn-zyme/source/src/advance/repeat/read/tests.rs";
pub(super) const MODEL: &str = "wtn-zyme/proof/ledger/replica_read.smt2";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/replica_read.smt2",
    include_bytes!("../../../../proof/ledger/replica_read.smt2"),
);
const BASE: &str = "wtn.snapshot";
const PARTS: [&str; 2] = ["train", "holdout"];

pub(crate) fn link(g: &mut Graph) {
    if !g.data.files.contains(FILE) {
        return;
    }
    for id in [
        "wtn-zyme#phase_scan",
        "wtn-zyme#wtn_phase_snapshot",
        "wtn-zyme#phase_costs",
        "wtn-zyme#phase_reduce",
        "wtn-zyme#phase_index",
        "wtn-zyme#phase_reduce_costs",
        "wtn-zyme#wtn_phase_source",
    ] {
        for file in [
            FILE,
            super::FILE,
            "wtn-zyme/source/src/advance/repeat/view.rs",
            "wtn-zyme/source/src/advance/repeat/cards.rs",
            "wtn-zyme/source/src/advance/repeat/limits.rs",
            "wtn-zyme/source/src/advance/repeat/score.rs",
            "wtn-zyme/source/src/native/duel/phase/sparse.rs",
            "wtn-zyme/source/src/native/duel/choice.rs",
            "wtn-zyme/source/src/native/duel/columns/samples/images.rs",
            "wtn-zyme/source/src/plan/work/request.rs",
        ] {
            g.data.link(id, "src", file);
        }
        g.data.link(id, "test", TEST);
        g.data.link(id, "checked_by", MODEL);
    }
}

pub(super) fn enabled(g: [&Graph; 2]) -> Result<bool> {
    let on = g[0].data.files.contains(FILE);
    require(
        g.iter().all(|h| {
            [FILE, TEST, MODEL]
                .iter()
                .all(|p| h.data.files.contains(*p) == on)
        }),
        "replica_read_version",
    )?;
    Ok(on)
}

pub(crate) fn known(id: &str) -> bool {
    id.rsplit_once('.')
        .is_some_and(|(q, n)| QUERIES.contains(&q) && matches!(n, "112" | "125"))
}

pub(super) fn request(args: &[Value]) -> bool {
    args.is_empty() || matches!(args, [q] if q.as_str().is_some_and(|s|QUERIES.contains(&s)))
}

fn keys(name: &str, part: &str) -> ([&'static str; 2], String) {
    if name == QUERIES[0] {
        (["phase_reduce", "phase_index"], part.into())
    } else {
        let prefix = if name == QUERIES[1] { "phases" } else { "runs" };
        (
            ["phase_ranges", "phase_ranges_index"],
            format!("{prefix}_{part}"),
        )
    }
}

pub(super) fn row<'a>(
    g: &'a Graph,
    table: &str,
    name: &str,
    part: &str,
    slot: usize,
) -> Result<&'a Value> {
    let mut it = g
        .ledger
        .as_ref()
        .and_then(Value::as_array)
        .ok_or("replica_read_ledger")?
        .iter()
        .filter(|r| r[0] == table && r[1] == name && r[slot] == part);
    let first = it.next().ok_or("replica_read_row")?;
    require(it.next().is_none(), "replica_read_duplicate")?;
    Ok(first)
}

fn identity(g: &Graph, name: &str, part: &str, slot: usize) -> Result<String> {
    let mut original = g
        .ledger
        .as_ref()
        .and_then(Value::as_array)
        .ok_or("replica_read_ledger")?
        .iter()
        .filter(|r| r[0] == "phase" && r[1] == name && r[2] == part && r[3].is_u64());
    let found = original.next().ok_or("replica_read_base")?;
    require(original.next().is_none(), "replica_read_duplicate")?;
    let original = found;
    let (tables, id) = keys(name, part);
    let meta = |table: &str| {
        row(
            g,
            table,
            &id,
            original[4].as_str().ok_or("replica_read_id")?,
            4,
        )
    };
    let a = meta(tables[0])?;
    let b = meta(tables[1])?;
    require(
        original[3] == slot
            && crate::record::digest(&original[4])
            && a[2] == json!([original[5][0], original[5][1]])
            && a[5] == b[5]
            && crate::record::digest(&a[5])
            && a[2] == b[2]
            && a[3] == b[3],
        "replica_read_identity",
    )?;
    score::identity(&json!([
        name,
        part,
        slot,
        original[4],
        a[2],
        a[3],
        a[5],
        score::row(g, "phase", "summary")?,
        score::row(g, tables[0], "scope")?,
        score::row(g, tables[1], "scope")?
    ]))
}

fn route<'a>(g: &'a Graph, table: &str, name: &str) -> Result<&'a Value> {
    if table != "phase" && name == QUERIES[0] {
        Ok(&score::row(g, table, "route")?[2])
    } else {
        Ok(&row(g, table, name, "route", 2)?[3])
    }
}

fn check_route(g: &Graph, name: &str, plain: bool, fast: bool) -> Result<()> {
    let [a, b] = keys(name, "").0;
    let r = route(g, "phase", name)?;
    let s = route(g, a, name)?;
    let cold = json!(plain.then_some(112));
    require(
        s == route(g, b, name)?
            && r["selected"] == cold
            && s["selected"] == json!(fast.then_some(125))
            && r["fallback"] == BASE
            && s["fallback"] == if plain { json!(112) } else { json!(BASE) }
            && [r, s].iter().all(|x| {
                x["authority"] == json!([])
                    && ["dispatch", "promote", "retry"]
                        .iter()
                        .all(|k| x[k] == false)
            }),
        "replica_read_route",
    )
}

fn original(wtn: &Pair, index: &Pair) -> Result<Pair> {
    let mut base = *wtn;
    for (left, right) in base.iter_mut().zip(index) {
        for (x, y) in left.iter_mut().zip(right) {
            require(
                x[..2] == y[..2] && x[4..] == y[4..],
                "replica_read_shared_sample",
            )?;
            x[4..].copy_from_slice(&y[2..4]);
        }
    }
    Ok(base)
}

fn observe(
    cards: &mut [Card; 2],
    name: &str,
    i: usize,
    key: String,
    wtn: &Pair,
    index: &Pair,
) -> Result<()> {
    let [plain, fast] = cards;
    let old = original(wtn, index)?;
    for j in 0..2 {
        let pass = |pair: &Pair| {
            assess_single(&pair[j])
                .map(|v| v["eligible"] == true)
                .ok_or("replica_read_samples")
        };
        plain.arm[j] &= pass(&old)?;
        fast.arm[j] &= pass(wtn)? && pass(index)?;
    }
    let refkey = |op: u64| score::identity(&json!([name, key, op]));
    plain.observe(PARTS[i], &old, refkey(112)?, true)?;
    fast.observe(PARTS[i], wtn, refkey(125)?, true)?;
    fast.observe(
        ["train_112", "holdout_112"][i],
        index,
        score::identity(&json!([key, 112, 125]))?,
        true,
    )
}

fn id(name: &str, op: u64) -> String {
    format!("{name}.{op}")
}

pub(super) fn extend(g: [&Graph; 2], images: &Compared, out: &mut Cards) -> Result<()> {
    for (n, name) in QUERIES.into_iter().enumerate() {
        let mut cards = [112, 125].map(|op| Card {
            arm: [true; 2],
            op: Some(op),
            ..Default::default()
        });
        for card in &mut cards {
            card.guard(g, images, "ledger", &id(name, card.op.unwrap()))?;
        }
        for (i, part) in PARTS.into_iter().enumerate() {
            let slot = n * 2 + i;
            let key = identity(g[0], name, part, slot)?;
            require(
                key == identity(g[1], name, part, slot)?,
                "replica_read_work",
            )?;
            let ([a, b], part) = keys(name, part);
            observe(
                &mut cards,
                name,
                i,
                key,
                &score::samples(g, a, &part)?,
                &score::samples(g, b, &part)?,
            )?;
        }
        for (j, h) in g.into_iter().enumerate() {
            check_route(h, name, cards[0].arm[j], cards[1].arm[j])?
        }
        for c in cards {
            require(
                out.insert(id(name, c.op.unwrap()), c).is_none(),
                "replica_read_collision",
            )?;
        }
    }
    Ok(())
}

fn pick(plain: &Card, fast: &Card) -> Option<u64> {
    if fast.reason().is_none() {
        Some(125)
    } else if plain.reason().is_none() {
        Some(112)
    } else {
        None
    }
}

impl Index {
    pub(super) fn has_reads(&self) -> bool {
        self.series[2].contains_key(&id(QUERIES[0], 112))
    }

    fn candidates(&self, name: &str) -> Option<[&Card; 2]> {
        let get = |op| self.series[2].get(&id(name, op));
        Some([get(112)?, get(125)?])
    }

    pub(super) fn read(&self, args: &[Value]) -> Option<Vec<Value>> {
        if !request(args) {
            return None;
        }
        if !self.has_reads() {
            return Some(vec![json!(["hold", "read_evidence_missing"])]);
        }
        let mut out = vec![
            json!(["read","prepared_frame","warm_files_cold_process",{"dispatch":false,"retry":false,"authority":[],"promote":false}]),
        ];
        match args {
            [] => {
                out.push(json!([
                    "query",
                    "selected",
                    "112_hold",
                    "125_hold",
                    "WTN_1000x_ns_B"
                ]));
                for name in QUERIES {
                    let [a, b] = self.candidates(name)?;
                    let op = pick(a, b);
                    let claim = op
                        .map(|o| if o == 112 { a } else { b })
                        .map(Card::thousand)
                        .unwrap_or_default();
                    out.push(json!([name, op, a.reason(), b.reason(), claim]));
                }
                out.push(json!(["work", ["replicate", "read", "query"]]));
            }
            [q] => {
                let name = q.as_str()?;
                let [a, b] = self.candidates(name)?;
                out.push(json!([
                    name,
                    "selected",
                    pick(a, b),
                    "reference",
                    BASE,
                    "no_implicit_fallback"
                ]));
                for card in [a, b] {
                    let key = id(name, card.op?);
                    out.push(json!([
                        card.op,
                        card.arm,
                        card.reason(),
                        card.thousand(),
                        ["work", ["replicate", "ledger", key]]
                    ]));
                    out.push(json!(["work", ["replicate", "strata", "ledger", 0, key]]));
                    out.push(json!(["work", ["replicate", "strata", "ledger", 1, key]]));
                }
                for p in PARTS {
                    let (tables, k) = keys(name, p);
                    for t in tables {
                        out.push(json!([p, "run", 0, ["work", ["pairs", t, k]]]));
                    }
                }
            }
            _ => return None,
        }
        out.push(json!(["proof", PROOF.0, crate::hash(PROOF.1)]));
        out.push(json!(["work", ["replicate", "images"]]));
        Some(out)
    }

    pub(crate) fn read_routes(&self, rows: &mut [Value]) -> Option<()> {
        if !self.has_reads() {
            return Some(());
        }
        for row in rows {
            let (name, slot, op) = match row[0].as_str() {
                Some("phase") if row[2] == "route" => (row[1].as_str()?, 3, 112),
                Some("phase_reduce" | "phase_index") if row[1] == "route" => (QUERIES[0], 2, 125),
                Some("phase_ranges" | "phase_ranges_index") if row[2] == "route" => {
                    (row[1].as_str()?, 3, 125)
                }
                _ => continue,
            };
            let [a, b] = self.candidates(name)?;
            let c = if op == 112 { a } else { b };
            let [ns, rss] = c.thousand();
            let fallback = if op == 125 && a.reason().is_none() {
                json!(112)
            } else {
                json!(BASE)
            };
            row[slot] = json!({"decision":c.reason().unwrap_or("validated"),"selected":c.reason().is_none().then_some(op),
                "fallback":fallback,"speed_1000x":ns,"memory_1000x":rss,
                "dispatch":false,"authority":[],"promote":false,"retry":false,
                "next":["work",["replicate","read",name]]});
        }
        Some(())
    }
}

#[cfg(test)]
mod tests;
