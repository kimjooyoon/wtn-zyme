use super::*;
mod trial;
const NAME: &str = "event_matrix";
const ORIGINAL: &str = "wtn.add+mcp.phases";
pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/phase/events/matrix.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/event_matrix.smt2",
    include_bytes!("../../../../../../proof/ledger/event_matrix.smt2"),
);
pub(crate) const LINKS: [(&str, &str); 4] = [
    ("wtn-zyme#commit_matrix", FILE),
    ("wtn-zyme#matrix_prepare", FILE),
    ("wtn-zyme#wtn_commit_matrix", FILE),
    ("wtn-zyme#event_matrix_costs", FILE),
];
pub(crate) const PATHS: [&str; 9] = [
    PROOF.0,
    "src/book/fused/matrix.rs",
    "bridge/src/native/matched/phase/events/tests/matrix.rs",
    "source/src/native/duel/phase/events/matrix.rs",
    "source/src/native/duel/phase/events/matrix/trial.rs",
    "src/agent/context/calls/policy/tranche/phase/matrix/commit.rs",
    "src/agent/context/calls/capabilities/query/show/history/matrix/commit.rs",
    "tests/capabilities/phase/matrix/commit.rs",
    "proof/ledger/phase_matrix.smt2",
];

fn header() -> Value {
    json!([
        hash(PROOF.1),
        hash(include_bytes!("matrix.rs")),
        hash(include_bytes!("matrix/trial.rs")),
        hash(include_bytes!("../matrix/cases.rs")),
        hash(include_bytes!("../matrix.rs")),
        hash(include_bytes!("../../../../../../src/book/fused/matrix.rs")),
        hash(include_bytes!(
            "../../../../../../src/book/fused/history.rs"
        )),
        hash(include_bytes!(
            "../../../../../../src/book/fused/history/resume.rs"
        )),
        hash(include_bytes!("../../../../../../src/book/fused/events.rs")),
        hash(include_bytes!(
            "../../../../../../bridge/src/native/matched/phase/events.rs"
        )),
        hash(include_bytes!(
            "../../../../../../bridge/src/native/matched/phase/history.rs"
        )),
        WARM,
        PAIRS
    ])
}

fn run(mut measure: impl FnMut(&trial::Trial, bool) -> Result<Vec<Sample>>) -> Result<Value> {
    let mut extra = vec![];
    for i in [3, 4, 5] {
        let job = trial::build(i)?;
        measure(&job, false).map_err(|e| format!("event_matrix/{i}/{e}"))?;
        extra.push(job.id);
    }
    let mut series = vec![];
    for i in 0..2 {
        let job = trial::build(i)?;
        let rows = measure(&job, true).map_err(|e| format!("event_matrix/{i}/{e}"))?;
        series.push(json!([job.id, job.ns, rows]));
    }
    Ok(json!([header(), extra, series]))
}

pub(super) fn collect(wt: &Path, zy: &Path, meter: &Path) -> Result<Value> {
    run(|job, paired| job.measure(wt, zy, meter, paired))
}

pub(super) fn replay(raw: &Value) -> Result<Vec<Value>> {
    check(
        raw.as_array().is_some_and(|a| a.len() == 3)
            && raw[0] == header()
            && raw[1].as_array().is_some_and(|a| a.len() == 3)
            && raw[2].as_array().is_some_and(|a| a.len() == 2),
        "event_matrix_header",
    )?;
    let mut pages = vec![
        json!([
            NAME,
            "scope",
            ORIGINAL,
            136,
            "prepared_requests",
            "warm_files_cold_process",
            "ack_payload_file_equal",
            "compile_137_ns_separate",
            "sum_process_ns",
            "max_process_peak_B",
            WARM,
            PAIRS,
            choice::LIMIT_BP,
            PROOF.0
        ]),
        json!([
            NAME,
            "fields",
            [
                "seed_B",
                "delta_B",
                "rpc_B",
                "frame_B",
                "payload_B",
                "resume_B"
            ],
            ["bounds", "rows", "prices", "prepare_ns"],
            "before_absent_cut_exact_later_exact",
            "fresh_host_grants",
            "recovery_outside_timing"
        ]),
    ];
    for (at, i) in [3, 4, 5].into_iter().enumerate() {
        let id = &raw[1][at];
        check(*id == trial::build(i)?.id, "event_matrix_control")?;
        pages.push(json!([NAME, "control", i, id[0], id[3], id[8], id[10]]))
    }
    let mut decisions = Vec::new();
    for (i, name) in PARTS.into_iter().enumerate() {
        let block = &raw[2][i];
        let id = &block[0];
        check(
            block.as_array().is_some_and(|a| a.len() == 3)
                && *id == trial::build(i)?.id
                && block[1].as_u64().is_some_and(|t| t > 0),
            "event_matrix_id",
        )?;
        let pairs = aggregate(&block[2])?;
        check(pairs.len() == PAIRS, "event_matrix_count")?;
        let m = choice::assess(&pairs).ok_or("event_matrix_order")?;
        pages.push(json!([
            NAME, name, "layout", id[0], id[1], id[2], id[3], block[1]
        ]));
        pages.push(json!([
            NAME,
            name,
            "before_delta_after_rpc_payload",
            id[4],
            id[5],
            id[6],
            id[7],
            id[8]
        ]));
        pages.push(json!([
            NAME,
            name,
            "seal_ticket_frame_read",
            id[9],
            id[10],
            id[11],
            id[12]
        ]));
        for j in 0..2 {
            pages.push(json!([
                NAME,
                name,
                m["metrics"][j],
                m["baseline"][j],
                m["candidate"][j],
                m["ratio_milli"][j]
            ]))
        }
        pages.push(json!([
            NAME,
            name,
            "pairs",
            format!("/ledger/raw/phase/3/9/2/{i}/2"),
            m["eligible"],
            m["reasons"]
        ]));
        decisions.push(m);
    }
    pages.push(json!([
        NAME,
        "route",
        route(136, ORIGINAL, &decisions),
        "independent_approval",
        "recover_only"
    ]));
    Ok(pages)
}

pub(in crate::native) fn probe() -> Result<Value> {
    super::super::super::rules::prove()?;
    let raw = collect(&path("WTN")?, &path("ZYME_BRIDGE")?, &path("ZYME_METER")?)?;
    Ok(
        json!({"pages":replay(&raw)?,"raw":raw,"dispatch":false,"retry":false,"authority":[],"promote":false}),
    )
}

#[test]
fn commit_matrix_records_substeps_and_receipt_aliases() -> Result<()> {
    let raw = run(|_, _| {
        Ok((0..PAIRS)
            .map(|j| (j, j % 2, [[110, 400], [100, 300], [100, 220]]))
            .collect())
    })?;
    let pages = replay(&raw)?;
    assert_eq!(pages.last().unwrap()[2]["selected"], 136);
    for p in [
        "/0/0",
        "/1/0/6",
        "/1/2/8",
        "/2/0/0/10",
        "/2/0/0/9",
        "/2/0/1",
        "/2/1/2/0/2/1/0",
        "/2/0/2/1/1",
    ] {
        let mut bad = raw.clone();
        *bad.pointer_mut(p).unwrap() = json!(0);
        assert!(replay(&bad).is_err(), "{p}");
    }
    Ok(())
}
