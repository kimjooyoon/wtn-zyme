use super::super::path;
use super::*;
use std::collections::BTreeMap;

mod input;
use input::Input;

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/phase/sweep.rs";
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
const SCOPE: [&str; 4] = ["0", "65535", "33554432", "1048576"];
const KEY: &str = "phase_sweep";
const PARTS: [&str; 2] = ["train", "holdout"];

fn header() -> Value {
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
    )
}

fn pairs(job: &Input, wt: &Path, zy: &Path, meter: &Path) -> Result<Vec<Row>> {
    let parts = job.parts();
    let run = |native: bool| -> Result<[u64; 2]> {
        let root = launch::fresh(&job.batch)?;
        let mut cmd = Command::new(meter);
        let m = if native {
            cmd.arg(zy)
                .arg("126")
                .arg(&root.0)
                .arg(&job.tag)
                .args(SCOPE);
            launch::isolated(cmd, &root.0, &job.frame, job.answer.len())?
        } else {
            cmd.arg(wt).arg(&root.0).args(["snapshot", "-"]);
            launch::measured_parts(cmd, &root.0, &parts, job.answer.len())?
        };
        launch::image(&root.0, &job.batch)?;
        check(
            m.stdout == job.answer,
            if native {
                "sweep_candidate"
            } else {
                "sweep_original"
            },
        )?;
        Ok(m.costs)
    };
    let mut rows = Vec::with_capacity(PAIRS);
    for j in 0..WARM + PAIRS {
        let reverse = !(j + WARM).is_multiple_of(2);
        let first = run(reverse)?;
        let second = run(!reverse)?;
        if j >= WARM {
            let ([a, b], [c, d]) = if reverse {
                (second, first)
            } else {
                (first, second)
            };
            rows.push([(j - WARM) as u64, u64::from(reverse), a, b, c, d]);
        }
    }
    Ok(rows)
}

pub(in crate::native::duel) fn collect(wt: &Path, zy: &Path, meter: &Path) -> Result<Value> {
    let mut trials = Vec::new();
    for i in 0..2 {
        let job = Input::new(i)?;
        let rows = pairs(&job, wt, zy, meter)?;
        trials.push(json!([job.identity, job.compile_ns, rows]));
    }
    Ok(json!([header(), trials]))
}

pub(super) fn replay(raw: &Value, history: &Value) -> Result<Vec<Value>> {
    let [proof, data] = raw.as_array().ok_or("sweep_raw")?.as_slice() else {
        return Err("sweep_fields".into());
    };
    let prior = proof.as_array().is_some_and(|p| p.len() == 8)
        && hash(&serde_json::to_vec(proof)?)
            == "8b80467fe18bf777f85e8775f40a96c941ba9d2ae7be64b9cfa7bd5f47457797";
    check(
        (prior || *proof == header()) && *history == lifecycle::verify(None)?,
        "sweep_bind",
    )?;
    let trials = data
        .as_array()
        .filter(|v| v.len() == 2)
        .ok_or("sweep_trials")?;
    let mut pages = vec![
        json!([
            KEY,
            "scope",
            ["WTN.snapshot", 126],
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
            KEY,
            "fields",
            ["first", "width", "step", "rows"],
            ["words_full", "words_read", "ids_full", "ids_read", "rolled"],
            ["WTN_B", "frame_B", "reply_B", "ledger_B"],
            ["min", "p50", "p95", "p99", "max", "spread_bp"],
            "floor_milli"
        ]),
        json!([
            KEY,
            "proof",
            PROOF.0,
            proof[0],
            "/ledger/raw/phase/8/0",
            SCOPE
        ]),
        json!([
            KEY,
            "lifecycle",
            "/ledger/raw/phase/2/1",
            history,
            [8, 256, -1, 9]
        ]),
    ];
    let mut decisions = vec![];
    for (i, part) in PARTS.into_iter().enumerate() {
        let [id, ns, rows] = trials[i].as_array().ok_or("sweep_entry")?.as_slice() else {
            return Err("sweep_size".into());
        };
        check(
            id == input::identity(i)? && ns.as_u64().is_some_and(|v| v > 0),
            "sweep_identity",
        )?;
        let rows: Vec<Row> = serde_json::from_value(rows.clone())?;
        check(rows.len() == PAIRS, "sweep_pair_count")?;
        let m = choice::assess(&rows).ok_or("sweep_series")?;
        pages.push(json!([KEY, part, "batch", id[0], id[1], id[2], id[3], ns]));
        pages.push(json!([
            KEY, part, "bindings", id[4], id[5], id[6], id[7], id[8]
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
            format!("/ledger/raw/phase/8/1/{i}/2"),
            m["reasons"],
            m["eligible"]
        ]));
        decisions.push(m);
    }
    pages.push(json!([
        KEY,
        "route",
        route(126, "wtn.snapshot", &decisions),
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
