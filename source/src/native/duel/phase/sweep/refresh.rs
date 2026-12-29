use super::*;

#[cfg(test)]
mod tests;
pub(super) const KEY: &str = "phase_refresh";
pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/phase/sweep/refresh.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/phase_refresh.smt2",
    include_bytes!("../../../../../../proof/ledger/phase_refresh.smt2"),
);
pub(crate) const PATHS: [&str; 7] = [
    PROOF.0,
    "src/book/phase/batch/compact/refresh.rs",
    "src/book/phase/batch/compact/refresh/tests.rs",
    "src/agent/context/calls/policy/tranche/phase/refresh.rs",
    "tests/capabilities/phase/refresh.rs",
    "source/src/native/duel/phase/sweep/refresh.rs",
    "source/src/native/duel/phase/sweep/refresh/tests.rs",
];

fn header() -> Value {
    json!([
        hash(PROOF.1),
        hash(include_bytes!("refresh.rs")),
        hash(include_bytes!(
            "../../../../../../src/book/phase/batch/compact/refresh.rs"
        )),
        hash(include_bytes!(
            "../../../../../../src/book/phase/batch/evaluate.rs"
        )),
        hash(&serde_json::to_vec(&patch::header()).unwrap())
    ])
}

fn identity(i: usize) -> Result<Value> {
    let raw = patch::input(i)?;
    let (old, rev, limit): (Value, Value, Value) = serde_json::from_slice(&raw)?;
    let q = json!([64, 139, old, rev, limit]);
    let mut a = wtn_zyme::Agent::open(None).map_err(|_| "refresh_agent")?;
    let actual = a.request(&q).map_err(|_| "refresh_receipt")?;
    let id = program::identity(i)?;
    let digest = hash(&serde_json::to_vec(&actual)?);
    check(
        id[4] == rev
            && id[5] == actual[4]
            && id[8] == digest
            && old[4] != actual[4]
            && actual[6] == false,
        "refresh_parity",
    )?;
    Ok(json!([hash(&raw), digest, hash(&serde_json::to_vec(&q)?)]))
}

fn prior(patch: &Value) -> Result<(usize, &'static str)> {
    let mut use_patch = true;
    for i in 0..2 {
        let rows: Vec<Row> = serde_json::from_value(patch[1][i][2].clone())?;
        check(rows.len() == PAIRS, "refresh_prior_size")?;
        use_patch &= choice::assess(&rows).ok_or("refresh_prior")?["eligible"] == true;
    }
    Ok(if use_patch {
        (4, "phase_read_patch")
    } else {
        (2, "phase_read_min")
    })
}

pub(super) fn split(mut raw: Value) -> Result<[Value; 2]> {
    let (mut fresh, mut arms) = (vec![], vec![]);
    for i in 0..2 {
        let (edits, timed): (Value, Vec<[u64; 4]>) = serde_json::from_value(raw[1][i].take())?;
        check(timed.len() == PAIRS, "refresh_meter")?;
        arms.push(timed);
        raw[1][i] = edits;
    }
    let (start, baseline) = prior(&raw)?;
    for (i, arm) in arms.into_iter().enumerate() {
        let old: Vec<Row> = serde_json::from_value(raw[1][i][2].clone())?;
        let rows = arm
            .into_iter()
            .zip(old)
            .map(|([j, order, t, h], r)| [j, order, r[start], r[start + 1], t, h])
            .collect::<Vec<_>>();
        fresh.push(json!([identity(i)?, raw[1][i][1], rows]));
    }
    let direct = json!([header(), fresh, raw[2], baseline]);
    Ok([raw, direct])
}

pub(in crate::native::duel::phase) fn replay(
    raw: &Value,
    edits: &Value,
    pages: &[Value],
) -> Result<Vec<Value>> {
    let (start, baseline) = prior(edits)?;
    let marker = if start == 4 { json!(134) } else { Value::Null };
    check(
        raw.as_array().is_some_and(|v| v.len() == 4)
            && raw[0] == header()
            && raw[1].as_array().is_some_and(|v| v.len() == 2)
            && raw[2] == edits[2]
            && raw[3] == baseline
            && edits[0] == patch::header()
            && pages.len() == 12
            && pages[0][0] == "phase_patch"
            && pages[11][2]["selected"] == marker,
        "refresh_header",
    )?;
    let mut out = vec![json!([
        KEY,
        "scope",
        [baseline, 139],
        [WARM, PAIRS, 64],
        "compiler_ns_peak_heap_B",
        "exclude_input_agent_stack_RSS_task",
        PROOF.0,
        raw[0][0],
        pages[0][8]
    ])];
    let mut decisions = vec![];
    for (i, part) in PARTS.into_iter().enumerate() {
        let trial = &raw[1][i];
        let id = identity(i)?;
        let source = &edits[1][i];
        check(
            trial.as_array().is_some_and(|v| v.len() == 3)
                && trial[0] == id
                && trial[1] == json!([WARM, PAIRS, 64])
                && trial[1] == source[1]
                && source[0] == json!([id[0], id[1]]),
            "refresh_identity",
        )?;
        let rows: Vec<Row> = serde_json::from_value(trial[2].clone())?;
        let old: Vec<Row> = serde_json::from_value(source[2].clone())?;
        let plan = program::identity(i)?;
        let minimum = 64 + 2 * plan[3][1].as_u64().ok_or("refresh_frame")?;
        check(
            rows.len() == PAIRS
                && rows.iter().zip(&old).all(|(r, s)| {
                    r[..2] == s[..2]
                        && r[2..4] == s[start..start + 2]
                        && r[5] == rows[0][5]
                        && r[5] >= minimum
                }),
            "refresh_baseline",
        )?;
        let m = choice::assess(&rows).ok_or("refresh_pairs")?;
        out.push(json!([
            KEY, part, "receipts", id, plan[4], plan[5], plan[7]
        ]));
        out.push(json!([
            KEY,
            part,
            "shared",
            format!("/ledger/raw/phase/14/1/{i}/2"),
            start,
            format!("/ledger/raw/phase/17/1/{i}/2")
        ]));
        for (j, k) in ["ns", "heap_B"].into_iter().enumerate() {
            out.push(json!([
                KEY,
                part,
                k,
                m["baseline"][j],
                m["candidate"][j],
                m["ratio_milli"][j]
            ]));
        }
        out.push(json!([KEY, part, "eligible", m["eligible"], m["reasons"]]));
        decisions.push(m);
    }
    out.push(json!([KEY, "route", route(139, baseline, &decisions)]));
    Ok(out)
}
