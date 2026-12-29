use super::super::path;
use super::*;
pub(super) mod cases;
pub(super) mod wire;

const KEY: &str = "phase_matrix";
pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/phase/matrix.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/phase_matrix.smt2",
    include_bytes!("../../../../../proof/ledger/phase_matrix.smt2"),
);
pub(crate) const PATHS: [&str; 15] = [
    PROOF.0,
    "src/book/phase/matrix.rs",
    "src/book/phase/matrix/evaluate.rs",
    "src/book/phase/matrix/schedule.rs",
    "src/book/phase/matrix/tests.rs",
    "src/book/phase/matrix/tests/storage.rs",
    "source/src/native/duel/phase/matrix.rs",
    "source/src/native/duel/phase/matrix/cases.rs",
    "source/src/native/duel/phase/matrix/wire.rs",
    "source/examples/zyme-meter.rs",
    "bridge/src/native/matched/phase/sweep.rs",
    "bridge/src/native/matched/phase/sweep/table.rs",
    "src/agent/context/calls/policy/tranche/phase/matrix.rs",
    "tests/capabilities/phase/matrix.rs",
    "src/agent/context/calls/capabilities/query/show/history/matrix.rs",
];

fn header() -> Value {
    json!([
        hash(PROOF.1),
        hash(include_bytes!("matrix.rs")),
        hash(include_bytes!("matrix/cases.rs")),
        hash(include_bytes!("matrix/wire.rs")),
        hash(include_bytes!("../../../../../src/book/phase/matrix.rs")),
        hash(include_bytes!(
            "../../../../../src/book/phase/matrix/evaluate.rs"
        )),
        hash(include_bytes!(
            "../../../../../src/book/phase/matrix/schedule.rs"
        )),
        hash(include_bytes!(
            "../../../../../bridge/src/native/matched/phase/sweep.rs"
        )),
        hash(include_bytes!("../../../../examples/zyme-meter.rs")),
        WARM,
        PAIRS,
        sweep::SCOPE
    ])
}

pub(super) fn original(raw: &[u8], answer: &[u8]) -> Result<()> {
    let rows: Vec<Value> = serde_json::Deserializer::from_slice(raw)
        .into_iter()
        .collect::<std::result::Result<_, _>>()?;
    check(
        rows.len() == 2
            && rows[0]["id"] == 0
            && rows[0]["result"].is_object()
            && rows[1]["id"] == 1
            && rows
                .iter()
                .all(|r| r["jsonrpc"] == "2.0" && r.get("error").is_none()),
        "matrix_envelope",
    )?;
    let result = &rows[1]["result"];
    check(
        result["isError"] != true
            && result["content"].as_array().is_some_and(|v| v.len() == 1)
            && result["content"][0]["type"] == "text"
            && result["content"][0]["text"]
                .as_str()
                .is_some_and(|s| s.as_bytes() == answer)
            && serde_json::to_vec(&result["structuredContent"])? == answer,
        "matrix_original",
    )
}

fn observe(job: &cases::Job, wt: &Path, zy: &Path, meter: &Path, paired: bool) -> Result<Vec<Row>> {
    let run = |native: bool| -> Result<[u64; 2]> {
        let root = launch::fresh(&job.ledger)?;
        let mut cmd = Command::new(meter);
        let m = if native {
            cmd.arg(zy)
                .arg("135")
                .arg(&root.0)
                .arg(&job.tag)
                .args(sweep::SCOPE);
            let m = launch::isolated(cmd, &root.0, &job.frame, job.answer.len())?;
            check(m.stdout == job.answer, "matrix_candidate")?;
            m
        } else {
            cmd.arg(wt).arg(&root.0).arg("mcp");
            let m = launch::isolated(cmd, &root.0, &job.original, 1 << 20)?;
            original(&m.stdout, &job.answer)?;
            m
        };
        launch::image(&root.0, &job.ledger)?;
        Ok(m.costs)
    };
    let mut rows = Vec::new();
    if !paired {
        run(false)?;
        run(true)?;
    } else {
        for j in 0..WARM + PAIRS {
            let reverse = !(j + WARM).is_multiple_of(2);
            let ([a, b], [c, d]) = if reverse {
                let zy = run(true)?;
                (run(false)?, zy)
            } else {
                (run(false)?, run(true)?)
            };
            if j >= WARM {
                rows.push([(j - WARM) as u64, u64::from(reverse), a, b, c, d])
            }
        }
    }
    Ok(rows)
}

fn record(mut measure: impl FnMut(&cases::Job, bool) -> Result<Vec<Row>>) -> Result<Value> {
    let mut controls = vec![];
    for i in 2..6 {
        let job = cases::make(i)?;
        measure(&job, false).map_err(|e| format!("case/{i}/{e}"))?;
        controls.push(job.id);
    }
    let mut blocks = vec![];
    for i in 0..2 {
        let job = cases::make(i)?;
        let rows = measure(&job, true).map_err(|e| format!("case/{i}/{e}"))?;
        blocks.push(json!([job.id, job.compile_ns, rows]));
    }
    Ok(json!([header(), blocks, controls]))
}

pub(super) fn collect(wt: &Path, zy: &Path, meter: &Path) -> Result<Value> {
    record(|job, paired| observe(job, wt, zy, meter, paired))
}

pub(super) fn replay(v: &Value) -> Result<Vec<Value>> {
    check(
        v.as_array().is_some_and(|a| a.len() == 3)
            && v[0] == header()
            && v[1].as_array().is_some_and(|s| s.len() == 2)
            && v[2].as_array().is_some_and(|s| s.len() == 4),
        "matrix_header",
    )?;
    let mut pages = vec![
        json!([
            KEY,
            "scope",
            "wtn.mcp.initialize.phases",
            135,
            "prepared_requests",
            "warm_files_cold_process",
            "payload_text_and_structured",
            "compile_ns_separate",
            "before_locks",
            WARM,
            PAIRS,
            choice::LIMIT_BP,
            PROOF.0
        ]),
        json!([
            KEY,
            "fields",
            ["first", "step", "count", "repeat"],
            [
                "base",
                "logical",
                "flat_points",
                "fold_points",
                "flat_words",
                "fold_words"
            ],
            ["rpc_B", "compact_call_B", "frame_B", "answer_B"],
            "min_reads_per_backend",
            "no_dispatch"
        ]),
    ];
    for i in 2..6 {
        let id = &v[2][i - 2];
        check(*id == cases::make(i)?.id, "matrix_control")?;
        pages.push(json!([KEY, "control", i, id[0], id[1], id[2], id[7]]));
    }
    let mut decisions = vec![];
    for (i, part) in ["train", "holdout"].into_iter().enumerate() {
        let block = &v[1][i];
        let id = &block[0];
        check(
            block.as_array().is_some_and(|s| s.len() == 3)
                && *id == cases::make(i)?.id
                && block[1].as_u64().is_some_and(|t| t > 0),
            "matrix_id",
        )?;
        let rows: Vec<Row> = serde_json::from_value(block[2].clone())?;
        check(rows.len() == PAIRS, "matrix_count")?;
        let m = choice::assess(&rows).ok_or("matrix_order")?;
        pages.push(json!([
            KEY, part, "shape", id[0], id[1], id[2], id[3], block[1], id[9]
        ]));
        pages.push(json!([
            KEY,
            part,
            "ledger_rpc_tag_answer_frame",
            id[4],
            id[5],
            id[6],
            id[7],
            id[8]
        ]));
        for k in 0..2 {
            pages.push(json!([
                KEY,
                part,
                m["metrics"][k],
                m["baseline"][k],
                m["candidate"][k],
                m["ratio_milli"][k]
            ]));
        }
        pages.push(json!([
            KEY,
            part,
            "pairs",
            format!("/ledger/raw/phase/15/1/{i}/2"),
            m["reasons"],
            m["eligible"]
        ]));
        decisions.push(m);
    }
    pages.push(json!([
        KEY,
        "route",
        route(135, "wtn.mcp.phases", &decisions),
        "explicit_grant"
    ]));
    Ok(pages)
}

pub(in crate::native) fn probe() -> Result<Value> {
    super::super::rules::prove()?;
    let raw = collect(&path("WTN")?, &path("ZYME_BRIDGE")?, &path("ZYME_METER")?)?;
    let pages = replay(&raw)?;
    Ok(
        json!({"raw":raw,"pages":pages,"authority":[],"dispatch":false,"retry":false,"promote":false}),
    )
}

#[test]
fn matrix_replays_only_complete_bound_pairs() -> Result<()> {
    let raw = record(|_, _| {
        Ok((0..PAIRS as u64)
            .map(|j| [j, j % 2, 200, 300, 100, 150])
            .collect())
    })?;
    assert_eq!(replay(&raw)?.last().unwrap()[2]["selected"], 135);
    for ptr in [
        "/0/0",
        "/1/0/0/2/3",
        "/1/0/1",
        "/1/1/2/0/2",
        "/1/0/2/1/1",
        "/2/0/7",
    ] {
        let mut bad = raw.clone();
        *bad.pointer_mut(ptr).unwrap() = json!(0);
        assert!(replay(&bad).is_err(), "{ptr}");
    }
    Ok(())
}
