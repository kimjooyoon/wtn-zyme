use super::super::path;
use super::*;
use wtn_zyme::book::phase::{Plan, seal};

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/phase/reduce.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/phase_reduce.smt2",
    include_bytes!("../../../../../proof/ledger/phase_reduce.smt2"),
);
const KEYS: [&str; 2] = ["phase_reduce", "phase_index"];

pub(super) fn header() -> Value {
    let mut proof = source_header();
    sparse::version::bind(&mut proof);
    proof
}

fn source_header() -> Value {
    json!([
        hash(PROOF.1),
        hash(include_bytes!("../../../../../src/book/phase/reduce.rs")),
        hash(include_bytes!(
            "../../../../../bridge/src/native/matched/phase.rs"
        )),
        hash(include_bytes!(
            "../../../../../bridge/src/native/projection.rs"
        ))
    ])
}

pub(super) fn identity(p: &Prepared) -> Result<Value> {
    let plan = Plan::open(&p.frame, &seal(&p.frame)).map_err(|_| "reduce_plan")?;
    let mut a = wtn_zyme::Agent::open(None).map_err(|_| "reduce_agent")?;
    let q = json!([64, 125, p.tag, hex::encode(&p.frame)]);
    let shape = a.request(&q).map_err(|_| "reduce_query")?;
    check(
        shape
            == json!([
                64,
                125,
                [1, plan.shape(), plan.bounds(), hash(&p.task.batch)],
                plan.reduction(),
                false
            ]),
        "reduce_shape",
    )?;
    Ok(json!([
        hash(&serde_json::to_vec(&p.id)?),
        plan.shape(),
        plan.reduction(),
        hash(&serde_json::to_vec(&shape)?)
    ]))
}

pub(in crate::native::duel) fn rows(base: &Value, entry: &Value) -> Result<[Vec<Row>; 2]> {
    let [identity, digest, extra] = entry.as_array().ok_or("reduce_series")?.as_slice() else {
        return Err("reduce_fields".into());
    };
    check(
        base.as_array().is_some_and(|r| r.len() == 3)
            && base[0] == identity[0]
            && base[1].as_u64().is_some_and(|n| n > 0)
            && *digest == hash(&serde_json::to_vec(base)?),
        "reduce_binding",
    )?;
    let mut wt: Vec<Row> = serde_json::from_value(base[2].clone())?;
    let next: Vec<[u64; 4]> = serde_json::from_value(extra.clone())?;
    check(wt.len() == PAIRS && next.len() == PAIRS, "reduce_size")?;
    let mut current = Vec::with_capacity(PAIRS);
    for (i, (r, [seq, order, ns, peak])) in wt.iter_mut().zip(next).enumerate() {
        check(
            seq == i as u64
                && order == (i % 2) as u64
                && r[..2] == [seq, order]
                && !r[2..].contains(&0)
                && ns > 0
                && peak > 0,
            "reduce_order",
        )?;
        current.push([seq, order, r[4], r[5], ns, peak]);
        r[4] = ns;
        r[5] = peak;
    }
    Ok([wt, current])
}

pub(super) fn previous(raw: &Value, base: &[Value], history: &Value) -> Result<Vec<Value>> {
    let mut old = source_header();
    old[1] = "5c8488a9a59e12348f9b29e0f69d6adfec183ef5d8f797fc44e59fcb644010f6".into();
    old[2] = "a9daf8487c3fdfa85df4bdfa073605d9c4386d1232be35927cbcc8ac2e393e3c".into();
    verify(raw, base, history, old)
}

pub(super) fn replay(raw: &Value, base: &[Value], history: &Value) -> Result<Vec<Value>> {
    verify(raw, base, history, header())
}

fn verify(raw: &Value, base: &[Value], history: &Value, expected: Value) -> Result<Vec<Value>> {
    let [proof, extra] = raw.as_array().ok_or("reduce_raw")?.as_slice() else {
        return Err("reduce_length".into());
    };
    check(
        *proof == expected && base.len() == 2 && *history == lifecycle::verify(None)?,
        "reduce_proof",
    )?;
    let extra = extra
        .as_array()
        .filter(|r| r.len() == 2)
        .ok_or("reduce_trials")?;
    let mut out = vec![];
    for (key, source) in KEYS.into_iter().zip([json!("WTN.snapshot"), json!(112)]) {
        out.push(json!([
            key,
            "scope",
            [source, 125],
            "warm_files_cold_process",
            "same_revision",
            "prepared_request",
            "elapsed_ns",
            "max_rss_B",
            PAIRS,
            WARM,
            choice::LIMIT_BP,
            PROOF.0,
            proof[0]
        ]));
        out.push(json!([
            key,
            "fields",
            ["positions", "visits"],
            ["word_masks", "point_reads"],
            ["min", "p50", "p95", "p99", "max", "spread_bp"],
            "floor_milli",
            ["WTN", 112, 125],
            "reverse_odd"
        ]));
        out.push(json!([key, "lifecycle", "/ledger/raw/phase/2/1", history]));
    }
    let mut trials = vec![];
    let mut old = vec![];
    for (i, part) in ["train", "holdout"].into_iter().enumerate() {
        let entry = &extra[i];
        let p = Prepared::new(1, i)?;
        check(entry[0] == identity(&p)?, "reduce_identity")?;
        let [a, b] = rows(&base[i], entry)?;
        let mut direct = choice::assess(&a).ok_or("reduce_direct")?;
        let prior = choice::assess(&b).ok_or("reduce_delta")?;
        for (key, m) in KEYS.into_iter().zip([&direct, &prior]) {
            out.push(json!([
                key,
                part,
                entry[0][1],
                entry[0][2],
                entry[0][0],
                entry[0][3]
            ]));
            for k in 0..2 {
                out.push(json!([
                    key,
                    part,
                    m["metrics"][k],
                    m["baseline"][k],
                    m["candidate"][k],
                    m["ratio_milli"][k]
                ]));
            }
            out.push(json!([
                key,
                part,
                "pairs",
                [
                    format!("/ledger/raw/phase/1/{i}/2"),
                    format!("/ledger/raw/phase/7/1/{i}/2")
                ],
                m["reasons"],
                m["eligible"]
            ]));
        }
        if prior["eligible"] != true {
            direct["eligible"] = false.into();
        }
        trials.push(direct);
        let points: Vec<Row> = serde_json::from_value(base[i][2].clone())?;
        old.push(choice::assess(&points).ok_or("reduce_original")?);
    }
    let previous = route(112, "wtn.snapshot", &old);
    let mut result = route(125, "wtn.snapshot", &trials);
    if previous["selected"] == 112 {
        result["fallback"] = 112.into();
    }
    for key in KEYS {
        out.push(json!([
            key,
            "route",
            result,
            "requires_both",
            "1000x_vs_WTN_only"
        ]));
    }
    Ok(out)
}

pub(in crate::native) fn probe() -> Result<Value> {
    super::super::rules::prove()?;
    let (wt, zy, meter) = (path("WTN")?, path("ZYME_BRIDGE")?, path("ZYME_METER")?);
    let controls = control(Some((&wt, &zy, &meter)))?;
    let history = lifecycle::verify(Some((&wt, &zy)))?;
    let (series, pack, raw) = pack::collect(&wt, &zy, &meter, true, None)?;
    let pages = replay(&raw, &series, &history)?;
    Ok(
        json!({"pages":pages,"raw":raw,"history":history,"controls":controls,"pack":pack,"series":series,"authority":[],"promote":false,"dispatch":false,"retry":false}),
    )
}

#[cfg(test)]
mod tests;
