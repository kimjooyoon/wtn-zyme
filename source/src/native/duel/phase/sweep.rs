use super::super::path;
use super::*;
use std::collections::BTreeMap;

pub(in crate::native) mod batch;
pub(in crate::native) mod cursor;
pub(in crate::native) mod ingest;
mod input;
pub(in crate::native) mod lowering;
pub(in crate::native) mod minimize;
pub(in crate::native) mod patch;
pub(in crate::native) mod program;
pub(in crate::native) mod refresh;
use input::Input;

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/phase/sweep.rs";
pub(crate) const LINKS: [(&str, &str); 26] = [
    ("wtn-zyme#phase_refresh", refresh::FILE),
    ("wtn-zyme#phase_refresh_costs", refresh::FILE),
    ("wtn-zyme#phase_ingest", ingest::FILE),
    ("wtn-zyme#wtn_phase_ingest", ingest::FILE),
    ("wtn-zyme#phase_ingest_costs", ingest::FILE),
    ("wtn-zyme#phase_matrix", matrix::FILE),
    ("wtn-zyme#wtn_phase_matrix", matrix::FILE),
    ("wtn-zyme#phase_matrix_costs", matrix::FILE),
    ("wtn-zyme#phase_patch", patch::FILE),
    ("wtn-zyme#phase_rebind", patch::FILE),
    ("wtn-zyme#phase_patch_costs", patch::FILE),
    ("wtn-zyme#phase_minimize", minimize::FILE),
    ("wtn-zyme#phase_pipeline", minimize::FILE),
    ("wtn-zyme#phase_minimize_costs", minimize::FILE),
    ("wtn-zyme#phase_lowering", lowering::FILE),
    ("wtn-zyme#phase_lowering_costs", lowering::FILE),
    ("wtn-zyme#phase_cursor", cursor::FILE),
    ("wtn-zyme#phase_program", program::FILE),
    ("wtn-zyme#wtn_phase_program", program::FILE),
    ("wtn-zyme#phase_program_costs", program::FILE),
    ("wtn-zyme#phase_sweep", FILE),
    ("wtn-zyme#wtn_phase_sweep", FILE),
    ("wtn-zyme#phase_sweep_costs", FILE),
    ("wtn-zyme#phase_batch", batch::FILE),
    ("wtn-zyme#wtn_phase_batch", batch::FILE),
    ("wtn-zyme#phase_batch_costs", batch::FILE),
];
pub(in crate::native::duel) fn paths() -> impl Iterator<Item = &'static str> {
    PATHS
        .into_iter()
        .chain(batch::PATHS)
        .chain(program::PATHS)
        .chain(ingest::PATHS)
        .chain(refresh::PATHS)
        .chain(cursor::PATHS)
        .chain(lowering::PATHS)
        .chain(minimize::PATHS)
        .chain(patch::PATHS)
}
pub(crate) const WINDOW: &str = "wtn-zyme/src/book/phase/sweep/window.rs";
pub(crate) const MODEL: (&str, &[u8]) = (
    "proof/ledger/phase_window.smt2",
    include_bytes!("../../../../../proof/ledger/phase_window.smt2"),
);
pub(in crate::native::duel) const PATHS: [&str; 9] = [
    PROOF.0,
    MODEL.0,
    "src/book/phase/sweep/window.rs",
    "src/book/phase/sweep.rs",
    "src/book/phase/sweep/tests.rs",
    "bridge/src/native/matched/phase/sweep.rs",
    "source/src/native/duel/phase/sweep/input.rs",
    "source/src/native/duel/phase/sweep/tests.rs",
    "source/src/native/duel/launch.rs",
];
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/phase_sweep.smt2",
    include_bytes!("../../../../../proof/ledger/phase_sweep.smt2"),
);
pub(super) const SCOPE: [&str; 4] = ["0", "65535", "33554432", "1048576"];
const KEY: &str = "phase_sweep";
const PARTS: [&str; 2] = ["train", "holdout"];

pub(super) fn header() -> Value {
    json!([
        hash(PROOF.1),
        hash(include_bytes!("../../../../../src/book/phase/sweep.rs")),
        hash(include_bytes!(
            "../../../../../bridge/src/native/matched/phase/sweep.rs"
        )),
        hash(include_bytes!("sweep/input.rs")),
        hash(include_bytes!("lifecycle.rs")),
        hash(include_bytes!("../launch.rs")),
        hash(include_bytes!("../../../../../src/book/phase/render.rs")),
        hash(&serde_json::to_vec(&reduce::header()).unwrap()),
        hash(include_bytes!(
            "../../../../../src/book/phase/sweep/window.rs"
        )),
        hash(MODEL.1)
    ])
}

pub(super) fn control(
    wt: &Path,
    zy: &Path,
    dir: &Path,
    ledger: &[u8],
    day: u64,
    names: &[Option<&str>; 9],
) -> Result<()> {
    let (compiled, frame, _) = input::code(ledger, [8, 256, -1, 9])?;
    let mut reads = String::new();
    let mut answers = vec![];
    for first in (0..=8).rev() {
        use std::fmt::Write;
        reads.push_str("phase_counts");
        let mut counts = BTreeMap::<_, usize>::new();
        for i in first..first + 256 {
            write!(reads, " c{i}")?;
            *counts
                .entry(names.get(i).copied().flatten().unwrap_or("missing"))
                .or_default() += 1;
        }
        reads.push('\n');
        serde_json::to_writer(&mut answers, &json!({"counts":counts,"day":day}))?;
        answers.push(10);
    }
    let original = launch::run(wt, 1, dir, reads.as_bytes(), answers.len())?;
    check(
        original.status.success() && original.stderr.is_empty() && original.stdout == answers,
        "sweep_ledger_wtn",
    )?;
    let mut cmd = Command::new(zy);
    cmd.arg("126")
        .arg(dir)
        .arg(compiled[4].as_str().ok_or("sweep_tag")?)
        .args(["0", "263", "2304", "1048576"]);
    let out = launch::capture(cmd, dir, &frame, answers.len())?;
    check(
        out.status.success() && out.stderr.is_empty() && out.stdout == answers,
        "sweep_ledger_native",
    )?;
    ingest::control(zy, dir, ledger, reads.as_bytes(), &answers)?;
    batch::control(wt, zy, dir, ledger, day, names)
}

fn pairs(
    job: &Input,
    wt: &Path,
    zy: &Path,
    meter: &Path,
    op: &str,
    extra: Option<&program::Candidate>,
) -> Result<[Vec<Row>; 3]> {
    let parts = job.parts();
    let run = |native: Option<(&str, &str, &[u8])>| -> Result<[u64; 2]> {
        let root = launch::fresh(&job.batch)?;
        let mut cmd = Command::new(meter);
        let m = if let Some((op, tag, frame)) = native {
            cmd.arg(zy).arg(op).arg(&root.0).arg(tag).args(SCOPE);
            launch::isolated(cmd, &root.0, frame, job.answer.len())?
        } else {
            cmd.arg(wt).arg(&root.0).args(["snapshot", "-"]);
            launch::measured_parts(cmd, &root.0, &parts, job.answer.len())?
        };
        launch::image(&root.0, &job.batch)?;
        check(
            m.stdout == job.answer,
            if native.is_some() {
                "sweep_candidate"
            } else {
                "sweep_original"
            },
        )?;
        Ok(m.costs)
    };
    let mut rows = Vec::with_capacity(PAIRS);
    let mut compact = Vec::new();
    let host = Some((op, job.tag.as_str(), job.frame.as_slice()));
    let mut imported = Vec::new();
    let ingest = || {
        extra
            .map(|_| ingest::timed(job, zy, meter, &parts))
            .transpose()
    };
    let packed = || {
        extra
            .map(|p| run(Some(("130", &p.tag, &p.frame))))
            .transpose()
    };
    for j in 0..WARM + PAIRS {
        let reverse = !(j + WARM).is_multiple_of(2);
        let ([a, b], [c, d], third, fourth) = if reverse {
            let fourth = ingest()?;
            let third = packed()?;
            let direct = run(host)?;
            (run(None)?, direct, third, fourth)
        } else {
            (run(None)?, run(host)?, packed()?, ingest()?)
        };
        if j >= WARM {
            let i = (j - WARM) as u64;
            rows.push([i, u64::from(reverse), a, b, c, d]);
            if let Some([time, memory]) = fourth {
                imported.push([i, u64::from(reverse), a, b, time, memory]);
            }
            if let Some([time, memory]) = third {
                compact.push([i, u64::from(reverse), a, b, time, memory]);
            }
        }
    }
    Ok([rows, compact, imported])
}

pub(in crate::native::duel) fn collect(wt: &Path, zy: &Path, meter: &Path) -> Result<Value> {
    series(wt, zy, meter, false)
}

pub(in crate::native::duel) fn series(
    wt: &Path,
    zy: &Path,
    meter: &Path,
    mixed: bool,
) -> Result<Value> {
    let mut trials = Vec::new();
    for i in 0..2 {
        let job = if mixed {
            Input::mixed(i)?
        } else {
            Input::new(i)?
        };
        let [rows, _, _] = pairs(&job, wt, zy, meter, if mixed { "127" } else { "126" }, None)?;
        trials.push(json!([job.identity, job.compile_ns, rows]));
    }
    let proof = if mixed { batch::header() } else { header() };
    Ok(json!([proof, trials]))
}

pub(super) fn replay(raw: &Value, history: &Value) -> Result<Vec<Value>> {
    verify(raw, history, false)
}

pub(super) fn verify(raw: &Value, history: &Value, mixed: bool) -> Result<Vec<Value>> {
    verify_op(raw, history, if mixed { 127 } else { 126 })
}

fn verify_op(raw: &Value, history: &Value, op: u64) -> Result<Vec<Value>> {
    let mixed = op != 126;
    let [proof, data] = raw.as_array().ok_or("sweep_raw")?.as_slice() else {
        return Err("sweep_fields".into());
    };
    let prior = proof.as_array().is_some_and(|p| p.len() == 8)
        && hash(&serde_json::to_vec(proof)?)
            == "8b80467fe18bf777f85e8775f40a96c941ba9d2ae7be64b9cfa7bd5f47457797";
    let prior = prior
        || (proof.as_array().is_some_and(|p| p.len() == 10)
            && hash(&serde_json::to_vec(proof)?)
                == "0e1f01f36b6687491b56e6c4d2bacd58ba5ab6da5f51234d599b59db20b57b1a");
    let (key, slot, model, valid) = match op {
        126 => (KEY, 8, PROOF.0, prior || *proof == header()),
        127 => (batch::KEY, 9, batch::PROOF.0, *proof == batch::header()),
        130 => (
            program::KEY,
            10,
            program::PROOF.0,
            *proof == program::header(),
        ),
        _ => return Err("sweep_variant".into()),
    };
    check(valid && *history == lifecycle::verify(None)?, "sweep_bind")?;
    let trials = data
        .as_array()
        .filter(|v| v.len() == 2)
        .ok_or("sweep_trials")?;
    let mut pages = vec![
        json!([
            key,
            "scope",
            ["WTN.snapshot", op],
            "phase_counts",
            "one_process_per_batch",
            "warm_file",
            "prepared_requests",
            "compile_ns_separate",
            "elapsed_ns",
            "max_rss_B",
            PAIRS,
            WARM,
            choice::LIMIT_BP
        ]),
        json!([
            key,
            "fields",
            if mixed {
                json!([["first", "width", "step", "rows"]])
            } else {
                json!(["first", "width", "step", "rows"])
            },
            if mixed {
                [
                    "words_full",
                    "words_read",
                    "ids_full",
                    "ids_union",
                    "segments",
                ]
            } else {
                ["words_full", "words_read", "ids_full", "ids_read", "rolled"]
            },
            ["WTN_B", "frame_B", "reply_B", "ledger_B"],
            ["min", "p50", "p95", "p99", "max", "spread_bp"],
            "floor_milli"
        ]),
        json!([
            key,
            "proof",
            model,
            proof[0],
            format!("/ledger/raw/phase/{slot}/0"),
            SCOPE
        ]),
        json!([
            key,
            "lifecycle",
            "/ledger/raw/phase/2/1",
            history,
            if mixed {
                json!(batch::CONTROL)
            } else {
                json!([8, 256, -1, 9])
            }
        ]),
    ];
    let mut decisions = vec![];
    for (i, part) in PARTS.into_iter().enumerate() {
        let [id, ns, rows] = trials[i].as_array().ok_or("sweep_entry")?.as_slice() else {
            return Err("sweep_size".into());
        };
        let expected = match op {
            130 => program::identity(i)?,
            127 => batch::identity(i)?,
            _ => input::identity(i)?,
        };
        check(
            id == expected && ns.as_u64().is_some_and(|v| v > 0),
            "sweep_identity",
        )?;
        let rows: Vec<Row> = serde_json::from_value(rows.clone())?;
        check(rows.len() == PAIRS, "sweep_pair_count")?;
        let m = choice::assess(&rows).ok_or("sweep_series")?;
        pages.push(json!([key, part, "batch", id[0], id[1], id[2], id[3], ns]));
        pages.push(json!([
            key, part, "bindings", id[4], id[5], id[6], id[7], id[8]
        ]));
        for k in 0..2 {
            pages.push(json!([
                key,
                part,
                m["metrics"][k],
                m["baseline"][k],
                m["candidate"][k],
                m["ratio_milli"][k]
            ]));
        }
        pages.push(json!([
            key,
            part,
            "pairs",
            format!("/ledger/raw/phase/{slot}/1/{i}/2"),
            m["reasons"],
            m["eligible"]
        ]));
        decisions.push(m);
    }
    pages.push(json!([
        key,
        "route",
        route(op, "wtn.snapshot", &decisions),
        "explicit_grant",
        "logical_positions",
        "fresh_process"
    ]));
    Ok(pages)
}

pub(in crate::native) fn probe() -> Result<Value> {
    super::super::rules::prove()?;
    let (wt, zy, meter) = (path("WTN")?, path("ZYME_BRIDGE")?, path("ZYME_METER")?);
    let history = lifecycle::verify(Some((&wt, &zy)))?;
    let raw = collect(&wt, &zy, &meter)?;
    let pages = replay(&raw, &history)?;
    Ok(
        json!({"pages":pages,"raw":raw,"history":history,"authority":[],"dispatch":false,"retry":false,"promote":false}),
    )
}

#[cfg(test)]
mod tests;
