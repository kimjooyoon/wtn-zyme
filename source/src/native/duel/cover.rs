use super::{PAIRS, Path, Result, Row, Value, WARM, check, choice, hash, json, launch, phase};
use std::{fs, process::Command};
use wtn_zyme::proof_cover::ReplayCover;

mod fixture;

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/cover.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/replay_cover.smt2",
    include_bytes!("../../../../proof/ledger/replay_cover.smt2"),
);
pub(super) const CASES: [&str; 2] = ["train", "holdout"];
const OUTPUTS: [&str; 2] = [
    "0089ab92535f3d45bc7be94037ec49f406283632f8b5ae77238e1a02bd574efa",
    "d2188d47e6a32ebd15231ab3cc5f87a1dcc3e53c21e4e571890d24a6c9379c91",
];

fn contract(i: usize, case: &fixture::Case) -> Result<Value> {
    let plan = ReplayCover::compile(&case.binding, &case.rows).map_err(|_| "cover_compile")?;
    let owners = plan.owners(&case.binding).ok_or("cover_context")?;
    let n = case.rows.as_array().ok_or("cover_rows")?.len();
    let calls = [n, owners.len()];
    check(calls == [[16, 2], [9, 3]][i], "cover_minimum")?;
    let extents = [
        [[5284, 76135], [839, 10608]],
        [[3136, 46959], [1182, 16485]],
    ][i];
    Ok(json!([
        CASES[i],
        calls,
        owners,
        plan.seal(),
        OUTPUTS[i],
        extents
    ]))
}

fn measure(meter: &Path, bin: &Path, part: usize) -> Result<Value> {
    let f = fixture::build(part != 0);
    let spec = contract(part, &f)?;
    let input = serde_json::to_vec(&(77, part != 0))?;
    let mut pairs = Vec::with_capacity(PAIRS);
    let mut oracle = None;
    for index in 0..WARM + PAIRS {
        let first = (index + WARM) % 2;
        let mut costs = [[0u64; 3]; 2];
        for arm in [first, 1 - first] {
            let dir = launch::fresh(&f.deals)?;
            fs::write(dir.0.join("market.needs"), &f.needs)?;
            let mut cmd = Command::new(meter);
            cmd.arg("1").arg(bin).arg(arm.to_string());
            let out = launch::isolated(cmd, &dir.0, &input, 1 << 20)?;
            super::review::verify_pair(&dir.0, &f.deals, &f.needs)?;
            let v = crate::record::record(&out.stdout)?;
            let [pages, ids, send, rx, child] = v.as_array().ok_or("cover_response")?.as_slice()
            else {
                return Err("cover_shape".into());
            };
            let expected = if arm == 0 {
                json!((0..spec[1][0].as_u64().ok_or("cover_n")?).collect::<Vec<_>>())
            } else {
                spec[2].clone()
            };
            check(
                *ids == expected && spec[5][arm] == json!([send, rx]),
                "cover_wire",
            )?;
            let actual = serde_json::to_vec(pages)?;
            check(hash(&actual) == OUTPUTS[part], "cover_output")?;
            if let Some(reference) = &oracle {
                check(*reference == actual, "cover_exact")?
            } else {
                oracle = Some(actual)
            }
            costs[arm] = [
                out.costs[0],
                out.costs[1],
                child.as_u64().filter(|n| *n > 0).ok_or("cover_child")?,
            ];
        }
        if index >= WARM {
            pairs.push((index - WARM, first, costs))
        }
    }
    Ok(json!([spec, pairs]))
}

pub(super) fn collect(meter: &Path, bin: &Path) -> Result<Value> {
    Ok(json!([
        hash(PROOF.1),
        measure(meter, bin, 0)?,
        measure(meter, bin, 1)?
    ]))
}

pub(super) fn pairs(raw: &Value, i: usize) -> Result<Vec<Row>> {
    super::review::paired::reduce(&raw[i + 1][1])
}

pub(super) fn verify(raw: &Value) -> Result<Vec<Value>> {
    check(
        raw.as_array().is_some_and(|v| v.len() == 3) && raw[0] == hash(PROOF.1),
        "cover_proof",
    )?;
    let mut entries = vec![];
    let mut scores = vec![];
    for (i, &case) in CASES.iter().enumerate() {
        let e = &raw[i + 1];
        let spec = contract(i, &fixture::build(i != 0))?;
        check(
            e.as_array().is_some_and(|r| r.len() == 2) && e[0] == spec,
            "cover_fixture",
        )?;
        let m = choice::assess(&pairs(raw, i)?).ok_or("cover_measure")?;
        entries.push(json!([
            "replay_cover",
            case,
            "calls",
            spec[1],
            "owners0",
            spec[2],
            "pin",
            spec[3]
        ]));
        entries.push(json!([
            "replay_cover",
            case,
            "mcp_tx_rx_B",
            spec[5],
            "pages_sha256",
            spec[4]
        ]));
        entries.push(json!(["replay_cover", case, "reference", m["baseline"]]));
        entries.push(json!(["replay_cover", case, "compiled", m["candidate"]]));
        entries.push(json!([
            "replay_cover",
            case,
            m["ratio_milli"],
            m["reasons"],
            ["work", ["pairs", "replay_cover", case, 0]]
        ]));
        scores.push(m)
    }
    entries.insert(
        0,
        json!([
            "replay_cover",
            "route",
            phase::route(77, "wtn.replay_checks", &scores)
        ]),
    );
    entries.insert(
        1,
        json!([
            "replay_cover",
            "scope",
            "anonymous_pinned_pair",
            "cold_worker+WTN",
            "maximum_individual_RSS",
            "ns_B",
            scores[0]["fields"],
            WARM,
            PAIRS,
            choice::LIMIT_BP
        ]),
    );
    Ok(entries)
}

pub(in crate::native) fn probe() -> Result<Value> {
    let raw = collect(&super::path("ZYME_METER")?, &super::path("WTN")?)?;
    Ok(json!([verify(&raw)?, raw]))
}

pub(crate) fn api() -> [Value; 3] {
    [
        json!([
            "native",
            [13, 113],
            "replay_cover original WTN and compiled approved replay_checks exact pages",
            "temporary_only"
        ]),
        json!([
            "work",
            "replay_cover|[replay_cover,train|holdout]",
            "minimum approved conditions pin calls resource veto no dispatch"
        ]),
        json!([
            "work",
            ["pairs", "replay_cover", "train|holdout", "index0?"],
            "exact WTN MCP cold worker elapsed_ns max_individual_peak_B"
        ]),
    ]
}

pub(super) fn link(g: &mut crate::Graph, node: &str) {
    if !g.data.files.contains(FILE) {
        return;
    }
    for id in ["wtn-zyme#replay_cover", "wtn-zyme#replay_cover_costs"] {
        g.data.link(id, "observed_on", node);
    }
    if let Some(rows) = g.ledger.as_ref().and_then(Value::as_array) {
        for r in rows
            .iter()
            .filter(|r| r[0] == "replay_cover" && r[2] == "calls")
        {
            if let Some(pin) = r[7].as_str() {
                let id = format!("replay_cover/{pin}");
                g.data.nodes.insert(id.clone());
                g.data.link("wtn-zyme#replay_cover", "observed_on", &id);
                g.data.link(&id, "observed_on", node);
                g.data.link(&id, "uses", "wtn#replay_checks");
                g.data.link(&id, "measured_by", FILE);
                g.data
                    .link(&id, "checked_by", "wtn-zyme/proof/ledger/replay_cover.smt2");
            }
        }
    }
    for file in [
        FILE,
        "wtn-zyme/source/src/native/duel/cover/fixture.rs",
        "wtn-zyme/source/src/native/duel/cover/worker.rs",
    ] {
        g.data.link(node, "measured_by", file);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sealed_pair_requires_both_corpora_and_both_peaks() -> Result<()> {
        let mut raw = json!([hash(PROOF.1)]);
        for i in 0..2 {
            let spec = contract(i, &fixture::build(i == 1))?;
            let rows = (0..PAIRS)
                .map(|n| (n, n % 2, [[100, 80, 100], [50, 40, 90]]))
                .collect::<Vec<_>>();
            raw.as_array_mut().unwrap().push(json!([spec, rows]));
        }
        let decision = |r: &Value| -> Result<Value> { Ok(verify(r)?[0][2].clone()) };
        assert_eq!(decision(&raw)?["selected"], 77);
        for idx in 1..=2 {
            for (k, high) in [(0, 60), (1, 101), (2, 101)] {
                let mut worse = raw.clone();
                worse[idx][1][3][2][1][k] = json!(high);
                let d = decision(&worse)?;
                assert!(d["selected"].is_null() && d["promote"] == false && d["dispatch"] == false);
            }
        }
        for p in [
            "/0",
            "/1/0/1/1",
            "/2/0/2/1",
            "/2/0/3",
            "/2/0/4",
            "/1/0/5/0/1",
            "/2/1/1/1",
            "/1/1/1/2/1/2",
        ] {
            let mut bad = raw.clone();
            *bad.pointer_mut(p).unwrap() = Value::Null;
            assert!(decision(&bad).is_err(), "{p}");
        }
        Ok(())
    }
}
