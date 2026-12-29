use super::*;
mod fixture;
pub(in crate::native) mod session;
pub(in crate::native) mod stage;

const KEY: &str = "event_snapshot";
const BASE: &str = "wtn.add+snapshot";
pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/phase/events/snapshot.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/event_snapshot.smt2",
    include_bytes!("../../../../../../proof/ledger/event_snapshot.smt2"),
);
pub(crate) const LINKS: [(&str, &str); 4] = [
    ("wtn-zyme#commit_snapshot", FILE),
    ("wtn-zyme#snapshot_prepare", FILE),
    ("wtn-zyme#wtn_commit_snapshot", FILE),
    ("wtn-zyme#event_snapshot_costs", FILE),
];
pub(crate) const PATHS: [&str; 10] = [
    PROOF.0,
    "src/book/fused/snapshot.rs",
    "bridge/src/native/matched/phase/events/tests/snapshot.rs",
    "source/src/native/duel/phase/events/snapshot.rs",
    "source/src/native/duel/phase/events/snapshot/fixture.rs",
    "src/agent/context/calls/policy/tranche/phase/snapshot.rs",
    "src/agent/context/calls/capabilities/query/show/history/snapshot.rs",
    "tests/capabilities/phase/snapshot.rs",
    "proof/ledger/phase_source.smt2",
    "source/src/native/duel/rules.rs",
];

pub(in crate::native::duel) fn paths() -> impl Iterator<Item = &'static str> {
    PATHS.into_iter().chain(stage::PATHS).chain(session::PATHS)
}

fn header() -> Value {
    json!([
        hash(PROOF.1),
        hash(include_bytes!("snapshot.rs")),
        hash(include_bytes!("snapshot/fixture.rs")),
        hash(include_bytes!("../source.rs")),
        hash(include_bytes!("../events.rs")),
        hash(include_bytes!("../../launch.rs")),
        hash(include_bytes!(
            "../../../../../../src/book/fused/snapshot.rs"
        )),
        hash(include_bytes!("../../../../../../src/book/fused/events.rs")),
        hash(include_bytes!(
            "../../../../../../src/book/fused/recovery.rs"
        )),
        hash(include_bytes!(
            "../../../../../../src/book/fused/history.rs"
        )),
        hash(include_bytes!(
            "../../../../../../src/book/fused/history/resume.rs"
        )),
        hash(include_bytes!("../../../../../../src/book/phase/source.rs")),
        hash(include_bytes!(
            "../../../../../../bridge/src/native/matched/phase/events.rs"
        )),
        hash(include_bytes!(
            "../../../../../../bridge/src/native/matched/phase/history.rs"
        )),
        PAIRS,
        WARM
    ])
}
pub(super) fn collect(wt: &Path, zy: &Path, meter: &Path) -> Result<Value> {
    gather(wt, zy, meter, |e, _| e.pairs(wt, zy, meter))
}

fn gather(
    wt: &Path,
    zy: &Path,
    meter: &Path,
    mut pair: impl FnMut(&Episode, &stage::Input) -> Result<Vec<Sample>>,
) -> Result<Value> {
    let dense = fixture::build(2)?;
    launch::original(wt, &dense.seed, &dense.task)?;
    dense.run(zy, meter)?;
    fixture::recover(&dense, zy)?;
    let mut series = Vec::new();
    for i in 0..PARTS.len() {
        let (e, input) = fixture::case(i)?;
        fixture::recover(&e, zy)?;
        let rows = pair(&e, &input)?;
        series.push(json!([e.id, e.unit.msr, rows]));
    }
    Ok(json!([header(), dense.id, series]))
}

pub(super) fn replay(raw: &Value) -> Result<Vec<Value>> {
    check(
        raw.as_array().is_some_and(|r| r.len() == 3)
            && raw[0] == header()
            && raw[1] == fixture::build(2)?.id
            && raw[2].as_array().is_some_and(|s| s.len() == PARTS.len()),
        "snapshot_schema",
    )?;
    let mut out = vec![
        json!([
            KEY,
            "scope",
            BASE,
            142,
            "equal_ack_snapshot_file",
            "prepared_requests",
            "warm_files_cold_process",
            "sum_elapsed_ns",
            "max_process_peak_B",
            "prepare143_ns_separate",
            "release_recovery_untimed",
            WARM,
            PAIRS,
            choice::LIMIT_BP,
            PROOF.0
        ]),
        json!([
            KEY,
            "control",
            112,
            raw[1],
            "before_absent_at_cut_later_head"
        ]),
        json!([
            KEY,
            "fields",
            [
                "seed_B",
                "append_B",
                "snapshot_B",
                "frame_B",
                "reply_B",
                "read120_B",
                "reads",
                "visits",
                "prepare_ns"
            ],
            ["before", "delta", "snapshot", "after", "reply", "ticket"]
        ]),
    ];
    let mut results = Vec::new();
    for (i, name) in PARTS.into_iter().enumerate() {
        let e = fixture::build(i)?;
        let v = &raw[2][i];
        check(
            v.as_array().is_some_and(|s| s.len() == 3)
                && v[0] == e.id
                && v[1].as_u64().is_some_and(|t| t > 0),
            "snapshot_case",
        )?;
        let rows = aggregate(&v[2])?;
        check(rows.len() == PAIRS, "snapshot_pairs")?;
        let m = choice::assess(&rows).ok_or("snapshot_order")?;
        let u = &e.unit;
        let t = &e.task;
        out.push(json!([
            KEY,
            name,
            "layout",
            v[0],
            141,
            [
                e.seed.len(),
                u.statements.len(),
                u.queries.len(),
                u.frame.len(),
                t.ack.len() + t.answers.len(),
                u.read[3][4],
                u.shape[0],
                u.shape[1],
                v[1]
            ]
        ]));
        out.push(json!([
            KEY,
            name,
            "digests",
            hash(&e.seed),
            hash(&u.statements),
            hash(&t.reads),
            hash(&t.batch),
            hash(&t.answers),
            u.ticket[2]
        ]));
        for j in 0..2 {
            out.push(json!([
                KEY,
                name,
                m["metrics"][j],
                m["baseline"][j],
                m["candidate"][j],
                m["ratio_milli"][j]
            ]));
        }
        out.push(json!([
            KEY,
            name,
            "pairs",
            format!("/ledger/raw/phase/3/10/2/{i}/2"),
            m["eligible"],
            m["reasons"]
        ]));
        results.push(m);
    }
    out.push(json!([
        KEY,
        "route",
        route(142, BASE, &results),
        "independent_grants",
        "never_retry"
    ]));
    Ok(out)
}
pub(in crate::native) fn probe() -> Result<Value> {
    super::super::super::rules::prove()?;
    let raw = collect(&path("WTN")?, &path("ZYME_BRIDGE")?, &path("ZYME_METER")?)?;
    Ok(
        json!({"pages":replay(&raw)?,"raw":raw,"authority":[],"dispatch":false,"retry":false,"promote":false}),
    )
}

#[test]
fn approval_recovery_and_timing_are_bound_before_route_selection() -> Result<()> {
    let samples: Vec<Sample> = (0..PAIRS)
        .map(|i| (i, i % 2, [[300, 200], [90, 200], [150, 150]]))
        .collect();
    let record = |i| -> Result<Value> { Ok(json!([fixture::build(i)?.id, 10, samples])) };
    let mut raw = json!([header(), fixture::build(2)?.id, [record(0)?, record(1)?]]);
    let pages = replay(&raw)?;
    assert!(
        pages
            .iter()
            .all(|r| serde_json::to_vec(r).unwrap().len() < 512)
    );
    let d = &pages.last().unwrap()[2];
    assert_eq!(d["selected"], 142);
    assert_eq!(d["authority"], json!([]));
    for k in [
        "dispatch",
        "retry",
        "promote",
        "speed_1000x",
        "memory_1000x",
    ] {
        assert_eq!(d[k], false);
    }
    for path in [
        "/0/1",
        "/1",
        "/2/0/0",
        "/2/0/1",
        "/2/1/2/0/2/0/0",
        "/2/0/2/0/2/1/0",
        "/2/1/2/1/1",
        "/2/1/2/0/2/2/1",
    ] {
        let mut bad = raw.clone();
        *bad.pointer_mut(path).unwrap() = json!(0);
        assert!(replay(&bad).is_err(), "{path}");
    }
    raw[2][1][2][0][2][2][0] = json!(999);
    let rejected = replay(&raw)?;
    assert_eq!(rejected.last().unwrap()[2]["decision"], "holdout");
    assert!(rejected.last().unwrap()[2]["selected"].is_null());
    Ok(())
}
