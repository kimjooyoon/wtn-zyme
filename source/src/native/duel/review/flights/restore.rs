use super::{Path, Result, Value, check, fixture, hash, json, market, paired};
use crate::native::duel::{Row, choice, phase};

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/review/flights/restore.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/Restore.smt2",
    include_bytes!("../../../../../../proof/ledger/Restore.smt2"),
);
pub(in crate::native::duel) const CASES: [&str; 4] = [
    "individual.train",
    "grouped.train",
    "individual.holdout",
    "grouped.holdout",
];

pub(in crate::native::duel) fn link(g: &mut crate::Graph, node: &str) {
    if !g.data.files.contains(FILE) {
        return;
    }
    for id in ["wtn-zyme#restore_reads", "wtn-zyme#restore_costs"] {
        g.data.link(id, "observed_on", node);
    }
    g.data.link(node, "measured_by", FILE);
    for path in [
        PROOF.0,
        "src/recovery/flights/restore.rs",
        "tests/capabilities/restore.rs",
        "src/recovery/tickets.rs",
        "src/recovery/flights.rs",
        "source/src/native/duel/review/flights/fixture.rs",
        "source/src/native/duel/review/flights/worker.rs",
        "source/src/native/duel/review/paired.rs",
        "source/src/native/duel/review/execute.rs",
    ] {
        let file = format!("wtn-zyme/{path}");
        if g.data.files.contains(&file) {
            g.data.link(node, "measured_by", &file);
        }
    }
}

struct Test {
    base: fixture::Case,
    wire: Vec<u8>,
    spec: Value,
}

fn test(part: usize) -> Result<Test> {
    let base = fixture::build(2 * part, true)?;
    let packet: Value = serde_json::from_slice(&base.input)?;
    let binding = &packet[1];
    let reviews = packet[2].as_array().ok_or("restore_sources")?;
    let mut events = packet[3].as_array().ok_or("restore_events")?.clone();
    let rows = reviews.iter().map(|r| &r[0]).collect::<Vec<_>>();
    let n = rows.len();
    check(n == 10 && rows[n - 1].is_null(), "restore_hold")?;
    let mut order = (0..n).collect::<Vec<_>>();
    for event in &mut events {
        let owner = event[0]
            .as_u64()
            .filter(|&i| i < n as u64)
            .ok_or("restore_owner")? as usize;
        event[0] = order.len().into();
        order.push(owner);
    }
    let expanded = order.iter().map(|&i| rows[i]).collect::<Vec<_>>();
    let owners = reviews[..n - 1]
        .iter()
        .enumerate()
        .map(|(i, r)| (i, &r[1]))
        .collect::<Vec<_>>();
    let slots = order
        .iter()
        .map(|&i| (i != n - 1).then_some(i))
        .collect::<Vec<_>>();
    let mut saved = b"zyme.tickets.1\0".to_vec();
    serde_json::to_writer(&mut saved, &(binding, &expanded))?;
    serde_json::to_writer(&mut saved, &(&owners, &slots))?;
    let seal = hash(&saved);
    let compact = json!({"rows":rows,"order":order});
    let wire = serde_json::to_vec(&(75, binding, &seal, &compact, &events))?;
    let plain = serde_json::to_vec(&(75, binding, &seal, &expanded, &events))?.len();
    check(
        wire.len() < base.input.len() && plain <= 1 << 18 && wire.len() < plain,
        "restore_volume",
    )?;
    let spec = json!([
        base.spec,
        expanded.len(),
        plain,
        wire.len(),
        hash(&wire),
        seal
    ]);
    Ok(Test { base, wire, spec })
}

pub(in crate::native::duel) fn collect(meter: &Path, wt: &Path) -> Result<Value> {
    let image = market::mixed();
    let mut parts = Vec::new();
    for part in 0..2 {
        let t = test(part)?;
        let mut trials = Vec::new();
        for control in 0..2 {
            trials.push(paired::compare_packets(
                meter,
                [wt, wt],
                &image,
                [(&t.base.input, control), (&t.wire, 1)],
                |v, mode, cost| t.base.verify(v, mode, cost),
            )?);
        }
        parts.push((t.spec, trials));
    }
    Ok(json!([hash(PROOF.1), parts]))
}

pub(in crate::native::duel) fn pairs(raw: &Value, index: usize) -> Result<Vec<Row>> {
    paired::reduce(&raw[1][index / 2][1][index % 2])
}

pub(in crate::native::duel) fn verify(raw: &Value) -> Result<Vec<Value>> {
    let [proof, parts] = raw.as_array().ok_or("restore_frame")?.as_slice() else {
        return Err("restore_frame".into());
    };
    check(
        *proof == hash(PROOF.1) && parts.as_array().is_some_and(|v| v.len() == 2),
        "restore_proof",
    )?;
    let mut rows = vec![json!([
        "restore",
        "boundary",
        "warm_files_cold_process",
        "prepared_inputs",
        "max_worker_or_wtn_peak_B",
        "no_host_remap_charge"
    ])];
    let mut scores = Vec::new();
    for part in 0..2 {
        let [spec, trials] = parts[part].as_array().ok_or("restore_part")?.as_slice() else {
            return Err("restore_part".into());
        };
        let t = test(part)?;
        check(
            spec == &t.spec && trials.as_array().is_some_and(|v| v.len() == 2),
            "restore_fixture",
        )?;
        rows.push(json!([
            "restore",
            (["train", "holdout"][part]),
            "events",
            spec[0][1],
            "approvals",
            spec[1],
            "ready72_plain75_compact75_B",
            [spec[0][2], spec[2], spec[3]],
            "individual_shared_reads",
            [spec[0][5][0][0], spec[0][5][1][0]],
            "outcome_sha256",
            spec[0][4]
        ]));
        let mut both = json!({"eligible":true,"speed_1000x":true,"memory_1000x":true});
        for control in 0..2 {
            let i = part * 2 + control;
            let m = choice::assess(&pairs(raw, i)?).ok_or("restore_pair")?;
            for key in ["eligible", "speed_1000x", "memory_1000x"] {
                both[key] = json!(both[key] == true && m[key] == true);
            }
            rows.push(json!([
                "restore",
                CASES[i],
                m,
                ["work", ["pairs", "restore", CASES[i], 0]]
            ]));
        }
        scores.push(both);
    }
    rows.insert(
        0,
        json!(["restore", "route", phase::route(75, "host", &scores)]),
    );
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_controls_and_both_workloads_must_pass() -> Result<()> {
        let costs = (0..31)
            .map(|i| (i, i % 2, [[100, 100, 50], [90, 90, 60]]))
            .collect::<Vec<_>>();
        let mut raw = json!([
            hash(PROOF.1),
            [
                [test(0)?.spec, [costs, costs]],
                [test(1)?.spec, [costs, costs]]
            ]
        ]);
        let chosen = verify(&raw)?;
        assert_eq!(chosen[0][2]["selected"], 75);
        assert_eq!(chosen[0][2]["speed_1000x"], false);
        for i in 0..4 {
            let mut bad = raw.clone();
            bad[1][i / 2][1][i % 2][30][2][1][2] = json!(120);
            assert!(verify(&bad)?[0][2]["selected"].is_null());
            bad[1][i / 2][1][i % 2][30][1] = json!(1);
            assert!(verify(&bad).is_err());
        }
        for path in [
            "/0",
            "/1/0/0/0/4",
            "/1/0/0/3",
            "/1/1/0/4",
            "/1/1/0/5",
            "/1/1/1/1",
        ] {
            let mut bad = raw.clone();
            *bad.pointer_mut(path).unwrap() = Value::Null;
            assert!(verify(&bad).is_err());
        }
        raw[1].as_array_mut().unwrap().reverse();
        assert!(verify(&raw).is_err());
        Ok(())
    }

    #[test]
    fn compact_program_rebuilds_original_slots_for_ready_reads() -> Result<()> {
        use wtn_zyme::recovery::ReadPlan;
        for i in 0..2 {
            let case = test(i)?;
            let original: Value = serde_json::from_slice(&case.base.input)?;
            let p: Value = serde_json::from_slice(&case.wire)?;
            let b = &original[1];
            let legacy = ReadPlan::compile(b, &original[2], &original[3]).unwrap();
            let restored = ReadPlan::restore(&p[1], &p[2], &p[3], &p[4]).unwrap();
            let q = legacy.reads(b).unwrap();
            assert_eq!(restored.reads(b), Some(q));
            let page = json!({"revision":b[1]});
            let seen = q.iter().map(|v| (v, &page)).collect::<Vec<_>>();
            let slots = legacy.route(b, &seen).unwrap();
            assert_eq!(restored.route(b, &seen), Some(slots));
            assert_eq!(slots[3], None);
            assert_eq!(
                json!(slots.iter().flatten().count()),
                case.base.spec[5][0][0]
            );
        }
        Ok(())
    }
}
