use super::*;
use std::{collections::BTreeMap, fmt::Write};

pub(crate) const KEY: &str = "event_windows";
pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/phase/events/windows.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/event_windows.smt2",
    include_bytes!("../../../../../../proof/ledger/event_windows.smt2"),
);
pub(crate) const LINKS: [(&str, &str); 3] = [
    ("wtn-zyme#commit_windows", FILE),
    ("wtn-zyme#wtn_commit_windows", FILE),
    ("wtn-zyme#event_windows_costs", FILE),
];
pub(crate) const PATHS: [&str; 7] = [
    PROOF.0,
    "src/book/fused/windows.rs",
    "bridge/src/native/matched/phase/events/tests/windows.rs",
    "src/agent/context/calls/policy/tranche/phase/windows.rs",
    "tests/capabilities/phase/windows.rs",
    "source/src/native/duel/phase/events/windows.rs",
    "source/src/native/duel/phase/events/corpus/fixture.rs",
];
type Ranges = &'static [[i32; 4]];
pub(super) const TRIALS: [Ranges; 2] = [
    &[[0, 1024, 1024, 16]],
    &[
        [0, 4096, 128, 33],
        [8192, 4096, -256, 33],
        [4, 3, 0, 4],
        [0, 8, 0, 1],
    ],
];

pub(super) fn header() -> Value {
    json!([
        hash(PROOF.1),
        hash(include_bytes!(
            "../../../../../../src/book/fused/windows.rs"
        )),
        hash(include_bytes!("../../../../../../src/book/fused/events.rs")),
        hash(include_bytes!(
            "../../../../../../src/book/fused/recovery.rs"
        )),
        hash(include_bytes!(
            "../../../../../../bridge/src/native/matched/phase/events.rs"
        )),
        hash(include_bytes!("../../../../../../bridge/src/main.rs")),
        hash(include_bytes!("corpus.rs")),
        hash(include_bytes!("corpus/fixture.rs")),
        hash(include_bytes!("../events.rs")),
        hash(include_bytes!("windows.rs")),
        hash(&serde_json::to_vec(&super::super::sweep::batch::header()).unwrap())
    ])
}

pub(super) fn control(i: usize) -> Ranges {
    if i.is_multiple_of(2) {
        &[[0, 2, 2, 5]]
    } else {
        &[[8, 1, 0, 2], [6, 4, -2, 4], [0, 9, 0, 1]]
    }
}

fn windows(spec: &[[i32; 4]]) -> impl Iterator<Item = std::ops::Range<usize>> + '_ {
    spec.iter().flat_map(|&[a, w, d, n]| {
        (0..n).map(move |j| {
            let p = (a + d * j) as usize;
            p..p + w as usize
        })
    })
}

pub(super) fn queries(spec: &[[i32; 4]]) -> Result<Vec<u8>> {
    let mut out = String::new();
    for span in windows(spec) {
        out.push_str("phase_counts");
        for id in span {
            write!(out, " c{id}")?;
        }
        out.push('\n');
    }
    Ok(out.into_bytes())
}

pub(super) fn answer(spec: &[[i32; 4]], day: u64, labels: &[&str]) -> Result<Vec<u8>> {
    let mut out = vec![];
    for span in windows(spec) {
        let mut counts = BTreeMap::new();
        for id in span {
            *counts
                .entry(labels.get(id).copied().unwrap_or("missing"))
                .or_insert(0usize) += 1;
        }
        serde_json::to_writer(&mut out, &json!({"counts":counts,"day":day}))?;
        out.push(10);
    }
    Ok(out)
}

pub(super) fn compare(
    (wt, zy): (&Path, &Path),
    reference: &Path,
    seed: &[u8],
    post: &[u8],
    ok: bool,
    pair: &program::Pair,
    ack: &[u8],
) -> Result<Vec<u8>> {
    let unit = &pair.legacy;
    let candidate = launch::fresh(seed)?;
    let output = launch::capture(
        unit.command(zy, &candidate.0),
        &candidate.0,
        &unit.frame,
        16384,
    )?;
    check(output.stderr.is_empty(), "windows_stderr")?;
    let view = if ok {
        let view = launch::run(wt, 1, reference, &unit.queries, 8192)?;
        check(
            view.status.success()
                && view.stderr.is_empty()
                && output.status.success()
                && output.stdout.strip_prefix(ack) == Some(view.stdout.as_slice()),
            "windows_poststate",
        )?;
        launch::image(reference, post)?;
        view.stdout
    } else {
        check(
            output.status.code() == Some(1) && output.stdout == ack,
            "windows_rollback",
        )?;
        Vec::new()
    };
    launch::image(&candidate.0, post)?;
    recovery::single(zy, &candidate.0, post, &unit.ticket, ok)?;
    launch::image(&candidate.0, post)?;
    if let Some(compact) = &pair.compact {
        program::verify(zy, seed, post, ok, compact, ack, &view)?;
    }
    Ok(view)
}

#[derive(Default)]
pub(super) struct Log {
    pub trace: Vec<Value>,
    pub program: Option<Vec<Value>>,
    pub recovered: recovery::Audit,
}

pub(super) fn verify_resume(
    a: &mut wtn_zyme::Agent,
    at: usize,
    digest: &str,
    q: &Value,
    ticket: &Value,
) -> Result<Value> {
    let saved = a
        .request(&json!([64, 129, at, digest, q, 16384]))
        .map_err(|_| "resume_prepare")?;
    let selector = if q[1] == 128 || q[1] == 131 {
        let select = a
            .request(&json!([64, 133, q[6], 14337]))
            .map_err(|_| "resume_selector")?;
        let mut minimized = q.clone();
        minimized[6] = select[4].clone();
        let replay = a
            .request(&json!([64, 129, at, digest, minimized, 16384]))
            .map_err(|_| "resume_minimum")?;
        let mut full = q.clone();
        full[7] = json!(16384);
        minimized[7] = full[7].clone();
        let old = a.request(&full).map_err(|_| "resume_original")?;
        let new = a.request(&minimized).map_err(|_| "resume_compact")?;
        check(
            saved == replay && old == new && old[3].is_string(),
            "resume_preserve",
        )?;
        if q[1] == 131 {
            let mut rows = q[6].as_array().ok_or("patch_spans")?.clone();
            let original = std::mem::replace(&mut rows[0], json!([65535, 1]));
            let input = a
                .request(&json!([64, 130, q[2], rows, 524288]))
                .map_err(|_| "patch_previous")?;
            let mut patch = q.clone();
            patch[6] = a
                .request(&json!([64, 134, input, [[0, 1, [original]]], 8192]))
                .map_err(|_| "patch_replace")?;
            let recovered = a
                .request(&json!([64, 129, at, digest, patch, 16384]))
                .map_err(|_| "patch_resume")?;
            patch[7] = full[7].clone();
            let changed = a.request(&patch).map_err(|_| "patch_commit")?;
            check(saved == recovered && old == changed, "patch_preserve")?;
        }
        json!([q[1], q[6]])
    } else {
        json!([q[6], q[7]])
    };
    let read = a
        .request(&json!([64, 120, ticket, selector, 16384]))
        .map_err(|_| "resume_read")?;
    let cap = if q[1] == 128 || q[1] == 131 {
        read[3][1].clone()
    } else {
        Value::Null
    };
    check(
        read[4].is_string() && saved == json!([64, 129, ticket, read, cap, false]),
        "resume_form",
    )?;
    Ok(read)
}

pub(super) fn binding(log: &[Value]) -> Result<Value> {
    let mut kinds = [0; 2];
    for row in log {
        kinds[usize::from(row[1].as_u64().ok_or("windows_slot")? % 2 != 0)] += 1;
    }
    Ok(json!([log.len(), kinds, hash(&serde_json::to_vec(log)?)]))
}

pub(super) fn collect(wt: &Path, zy: &Path, meter: &Path, log: &[Value]) -> Result<Value> {
    let mut raw = vec![];
    for (i, spec) in TRIALS.into_iter().enumerate() {
        let case = Episode::load(i, Some(spec))?;
        raw.push(json!([case.id, case.unit.msr, case.pairs(wt, zy, meter)?]));
    }
    Ok(json!([header(), binding(log)?, raw]))
}

pub(super) fn replay(data: &Value, log: &[Value], control: &Value) -> Result<Vec<Value>> {
    let [proof, corpus, series] = data.as_array().ok_or("windows_raw")?.as_slice() else {
        return Err("windows_raw".into());
    };
    check(
        *proof == header()
            && *corpus == binding(log)?
            && control[0] == log.len()
            && series.as_array().is_some_and(|v| v.len() == 2),
        "windows_model",
    )?;
    let mut out = vec![
        json!([
            KEY,
            "scope",
            "wtn.add+snapshot",
            128,
            "prepared_requests",
            "sum_elapsed_ns",
            "max_process_peak_B",
            "compile_separate",
            "equal_receipt_poststate_file",
            PAIRS,
            WARM,
            choice::LIMIT_BP
        ]),
        json!([
            KEY,
            "control",
            control,
            corpus,
            PROOF.0,
            proof[0],
            "/ledger/raw/phase/3/6/0"
        ]),
        json!([
            KEY,
            "fields",
            [
                "seed_B",
                "append_B",
                "wtn_read_B",
                "frame_B",
                "reply_B",
                "compile_ns",
                "writes",
                "positions",
                "lookups"
            ],
            ["min", "p50", "p95", "p99", "max", "spread_bp"]
        ]),
    ];
    let mut stages = vec![];
    for (i, part) in PARTS.into_iter().enumerate() {
        let e = Episode::load(i, Some(TRIALS[i]))?;
        let u = &e.unit;
        let record = &series[i];
        check(
            record.as_array().is_some_and(|a| a.len() == 3)
                && record[0] == e.id
                && record[1].as_u64().is_some_and(|n| n > 0)
                && u.frame[4] == 126 + i as u8
                && record[2].as_array().is_some_and(|r| r.len() == PAIRS),
            "windows_trial",
        )?;
        let m = choice::assess(&aggregate(&record[2])?).ok_or("windows_pairs")?;
        out.push(json!([
            KEY,
            part,
            e.id,
            TRIALS[i],
            u.frame[4],
            [
                e.seed.len(),
                u.statements.len(),
                e.task.reads.len(),
                u.frame.len(),
                e.task.ack.len() + e.task.answers.len(),
                record[1],
                u.writes,
                u.shape[0],
                u.shape[1]
            ]
        ]));
        for j in 0..2 {
            out.push(json!([
                KEY,
                part,
                m["metrics"][j],
                m["baseline"][j],
                m["candidate"][j],
                m["ratio_milli"][j]
            ]));
        }
        out.push(json!([
            KEY,
            part,
            "pairs",
            format!("/ledger/raw/phase/3/6/2/{i}/2"),
            m["eligible"],
            m["reasons"]
        ]));
        stages.push(m);
    }
    out.push(json!([
        KEY,
        "route",
        route(128, "wtn.add+snapshot", &stages),
        "before_submission_only",
        "uncertain_read_117"
    ]));
    Ok(out)
}

pub(in crate::native) fn probe() -> Result<Value> {
    super::super::super::rules::prove()?;
    let (wt, zy, meter) = (path("WTN")?, path("ZYME_BRIDGE")?, path("ZYME_METER")?);
    let mut log = Log::default();
    let (controls, _) = corpus::exercise(Some((&wt, &zy)), Some(&mut log))?;
    let raw = collect(&wt, &zy, &meter, &log.trace)?;
    Ok(
        json!({"pages":replay(&raw,&log.trace,&controls)?,"raw":raw,"control":controls,"dispatch":false,"authority":[],"promote":false,"retry":false}),
    )
}

#[test]
fn checks_do_not_cross_modes_or_cases() -> Result<()> {
    let mut log = Log::default();
    let (c, _) = corpus::exercise(None, Some(&mut log))?;
    let log = log.trace;
    let mut rows = vec![];
    for (i, t) in TRIALS.into_iter().enumerate() {
        let e = Episode::load(i, Some(t))?;
        let samples: Vec<Sample> = (0..PAIRS)
            .map(|j| (j, j % 2, [[4000, 8000], [2000, 8000], [4, 4]]))
            .collect();
        rows.push(json!([e.id, e.unit.msr, samples]));
    }
    let raw = json!([header(), binding(&log)?, rows]);
    let pick = |r: &Value| -> Result<Value> { Ok(replay(r, &log, &c)?.pop().unwrap()[2].clone()) };
    let select = pick(&raw)?;
    assert_eq!(select["selected"], 128);
    assert_eq!(select["authority"], json!([]));
    assert_eq!(select["dispatch"], false);
    assert_eq!(select["retry"], false);
    for (path, replacement) in [
        ("/0/0", json!("bad")),
        ("/1/2", c[5].clone()),
        ("/2/0/0", raw[2][1][0].clone()),
        ("/2/1/1", json!(0)),
        ("/2/0/2/0/1", json!(1)),
        ("/2/1/2/2/2/1/0", json!(u64::MAX)),
    ] {
        let mut bad = raw.clone();
        *bad.pointer_mut(path).unwrap() = replacement;
        assert!(pick(&bad).is_err());
    }
    let mut noisy = raw;
    noisy[2][1][2][2][2][2][0] = json!(40000);
    assert_eq!(pick(&noisy)?["selected"], Value::Null);
    Ok(())
}
