use super::*;
use wtn_zyme::book::{
    phase::{PhaseBook, Plan, seal},
    post::input::decode,
};

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/phase/ranges.rs";
pub(crate) const KERNEL: &str = "wtn-zyme/src/book/phase/reduce/ranges.rs";
pub(crate) const MODEL: &str = "wtn-zyme/proof/ledger/phase_ranges.smt2";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/phase_ranges.smt2",
    include_bytes!("../../../../../proof/ledger/phase_ranges.smt2"),
);
const WTN: &str = "phase_ranges";
const FRAME: &str = "phase_ranges_index";

pub(super) fn header() -> Value {
    json!([
        hash(PROOF.1),
        hash(include_bytes!("ranges.rs")),
        hash(include_bytes!(
            "../../../../../src/book/phase/reduce/ranges.rs"
        )),
        hash(include_bytes!("../../../../../src/book/phase/render.rs")),
        hash(include_bytes!("../../../../../src/book/post/input.rs")),
        hash(include_bytes!("../phase.rs")),
        reduce::header()
    ])
}

pub(in crate::native) fn link(g: &mut crate::Graph) {
    if !g.data.files.contains(FILE) {
        return;
    }
    for id in [
        "wtn-zyme#phase_index",
        "wtn-zyme#phase_reduce_costs",
        "wtn-zyme#wtn_phase_source",
    ] {
        for path in [
            FILE,
            KERNEL,
            "wtn-zyme/src/book/phase/reduce.rs",
            "wtn-zyme/bridge/src/native/matched/phase.rs",
            "wtn-zyme/src/book/phase/render.rs",
            "wtn-zyme/source/src/native/duel/phase/sparse/version.rs",
            "wtn-zyme/source/src/native/duel/scale/build.rs",
            "wtn-zyme/source/src/native/duel/columns/samples/source.rs",
        ] {
            g.data.link(id, "src", path);
        }
        for path in [
            "wtn-zyme/src/book/phase/reduce/ranges/tests.rs",
            "wtn-zyme/source/src/native/duel/phase/ranges/tests.rs",
            "wtn-zyme/bridge/src/native/matched/phase/reduction.rs",
        ] {
            g.data.link(id, "test", path);
        }
        g.data.link(id, "checked_by", MODEL);
        g.data
            .link(id, "measured_by", "wtn-zyme/ci/ledger-pairs.sh");
    }
}

pub(in crate::native::duel) fn cases() -> impl Iterator<Item = (usize, &'static str)> {
    source::CASES.into_iter().enumerate().take(6).skip(2)
}
pub(in crate::native::duel) fn refs(i: usize) -> Value {
    json!([
        format!("/ledger/raw/phase/1/{i}/2"),
        format!("/ledger/raw/phase/19/1/{}/2", i - 2)
    ])
}

fn identity(p: &Prepared) -> Result<Value> {
    let mut state = PhaseBook::default();
    for line in std::str::from_utf8(&p.task.batch)?.lines() {
        let e = decode(line).ok_or("ranges_decode")?;
        check(
            state.apply(e).map_err(|_| "ranges_apply")?[0] == 1,
            "ranges_accepted",
        )?;
    }
    let plan = Plan::open(&p.frame, &seal(&p.frame)).map_err(|_| "ranges_plan")?;
    let visits = plan.indexed_run_count(&state).ok_or("ranges_fallback")?;
    check(
        visits > 0
            && visits * 2 <= plan.shape()[1]
            && p.tag == hex::encode(seal(&p.frame))
            && hex::encode(plan.revision()) == hash(&p.task.batch)
            && plan.indexed_ranges(&state).map_err(|_| "ranges_read")? == p.task.answers
            && plan.indexed(&state).map_err(|_| "ranges_previous")? == p.task.answers,
        "ranges_identity",
    )?;
    Ok(json!([
        hash(&serde_json::to_vec(&p.id)?),
        p.frame[2],
        plan.shape(),
        visits,
        hash(&p.task.reads),
        hash(&p.task.answers),
        p.tag
    ]))
}

pub(super) fn record(p: &Prepared, base: &Value, rows: Vec<[u64; 4]>) -> Result<Value> {
    Ok(json!([
        identity(p)?,
        hash(&serde_json::to_vec(base)?),
        rows
    ]))
}

pub(super) fn replay(raw: &Value, series: &[Value]) -> Result<Vec<Value>> {
    check(
        raw.as_array().is_some_and(|v| v.len() == 2)
            && raw[0] == header()
            && raw[1].as_array().is_some_and(|v| v.len() == 4)
            && series.len() == 6,
        "ranges_header",
    )?;
    let mut out = vec![];
    for (key, arm) in [(WTN, json!("WTN.snapshot")), (FRAME, json!(112))] {
        out.push(json!([
            key,
            "scope",
            [arm, 125],
            "prepared_frame",
            "warm_files_cold_process",
            PAIRS,
            WARM,
            choice::LIMIT_BP,
            PROOF.0,
            raw[0][0]
        ]));
        out.push(json!([
            key,
            "fields",
            ["positions", "visits"],
            "model_segments",
            ["min", "p50", "p95", "p99", "max", "spread_bp"],
            "worst_ratio_milli"
        ]));
    }
    let mut matched = vec![];
    let mut previous = vec![];
    for (i, name) in cases() {
        let base = &series[i];
        let entry = &raw[1][i - 2];
        let p = Prepared::new(1 << (i / 2), i % 2)?;
        check(entry[0] == identity(&p)?, "ranges_subject")?;
        let [a, b] = reduce::rows(base, entry)?;
        let mut direct = choice::assess(&a).ok_or("ranges_WTN")?;
        let frame = choice::assess(&b).ok_or("ranges_frame")?;
        for (key, m) in [(WTN, &direct), (FRAME, &frame)] {
            out.push(json!([
                key,
                name,
                entry[0][2],
                entry[0][3],
                entry[0][0],
                entry[0][6]
            ]));
            for k in 0..2 {
                out.push(json!([
                    key,
                    name,
                    m["metrics"][k],
                    m["baseline"][k],
                    m["candidate"][k],
                    m["ratio_milli"][k]
                ]));
            }
            out.push(json!([
                key,
                name,
                "pairs",
                refs(i),
                m["eligible"],
                m["reasons"]
            ]));
        }
        if frame["eligible"] != true {
            direct["eligible"] = false.into();
        }
        matched.push(direct);
        let rows: Vec<Row> = serde_json::from_value(base[2].clone())?;
        previous.push(choice::assess(&rows).ok_or("ranges_baseline")?);
        if i % 2 == 1 {
            let mut result = route(125, "wtn.snapshot", &matched);
            if route(112, "wtn.snapshot", &previous)["selected"] == 112 {
                result["fallback"] = 112.into();
            }
            for key in [WTN, FRAME] {
                out.push(json!([
                    key,
                    QUERIES[i / 2],
                    "route",
                    result,
                    "both_required",
                    "1000x_vs_WTN_only"
                ]));
            }
            matched.clear();
            previous.clear();
        }
    }
    Ok(out)
}

pub(super) fn append<const INDEXED: bool>(
    wt: &Path,
    zy: &Path,
    meter: &Path,
    series: &mut Vec<Value>,
    mut observed: Option<&mut Vec<Value>>,
) -> Result<Value> {
    let mut extra = Vec::new();
    for (i, _) in cases() {
        let p = Prepared::new(1 << (i / 2), i % 2)?;
        let mut third = Vec::new();
        let rows = measure(
            &p,
            wt,
            zy,
            meter,
            INDEXED.then_some(&mut third),
            observed.as_deref_mut(),
        )?;
        let base = json!([hash(&serde_json::to_vec(&p.id)?), p.ns, rows]);
        if INDEXED {
            extra.push(record(&p, &base, third)?);
        }
        series.push(base);
    }
    Ok(json!([header(), extra]))
}

pub(in crate::native) fn probe() -> Result<Value> {
    use super::super::{path, rules};
    rules::prove_model(PROOF)?;
    let (wt, zy, meter) = (path("WTN")?, path("ZYME_BRIDGE")?, path("ZYME_METER")?);
    let mut series = vec![Value::Null; 2];
    let raw = append::<true>(&wt, &zy, &meter, &mut series, None)?;
    let pages = replay(&raw, &series)?;
    Ok(
        json!({"local":true,"build_verified":false,"series":series,"raw":raw,"pages":pages,
        "authority":[],"dispatch":false,"retry":false,"promote":false}),
    )
}

#[cfg(test)]
mod tests;
