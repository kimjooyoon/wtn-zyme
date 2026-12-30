use super::*;
use crate::native::duel::path;

mod corpus;
pub(in crate::native) mod matrix;
pub(in crate::native) mod program;
pub(in crate::native) mod recovery;
pub(in crate::native) mod sequence;
pub(in crate::native) mod snapshot;
#[cfg(test)]
mod tests;
pub(in crate::native) mod windows;

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/phase/events.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/event_commit.smt2",
    include_bytes!("../../../../../proof/ledger/event_commit.smt2"),
);
const KEY: &str = "event_commit";
const PARTS: [&str; 2] = ["train", "holdout"];
type Sample = (usize, usize, [[u64; 2]; 3]);

struct Episode {
    seed: Vec<u8>,
    unit: corpus::Unit,
    task: Task,
    id: String,
}

impl Episode {
    fn new(part: usize) -> Result<Self> {
        Self::load(part, None)
    }
    fn load(part: usize, spec: Option<&[[i32; 4]]>) -> Result<Self> {
        Self::variant(part, spec, false)
    }
    fn variant(part: usize, spec: Option<&[[i32; 4]]>, compact: bool) -> Result<Self> {
        let (seed, unit, task) = corpus::fixture(part, spec, compact)?;
        let id = hash(&serde_json::to_vec(&(
            if compact {
                program::KEY
            } else if spec.is_some() {
                windows::KEY
            } else {
                KEY
            },
            part,
            hash(&seed),
            hash(&task.batch),
            hash(&task.reads),
            hash(&task.ack),
            hash(&task.answers),
            hash(&unit.frame),
            &unit.words,
        ))?);
        Ok(Self {
            seed,
            unit,
            task,
            id,
        })
    }

    fn run(&self, zy: &Path, meter: &Path) -> Result<[u64; 2]> {
        self.run_bytes(zy, meter, &self.unit.frame)
    }

    fn run_bytes(&self, zy: &Path, meter: &Path, input: &[u8]) -> Result<[u64; 2]> {
        let d = launch::fresh(&self.seed)?;
        let c = self.unit.command(zy, &d.0);
        let mut m = Command::new(meter);
        m.arg(c.get_program()).args(c.get_args());
        let answer = launch::isolated(
            m,
            &d.0,
            input,
            self.task.ack.len() + self.task.answers.len(),
        )?;
        launch::image(&d.0, &self.task.batch)?;
        check(
            answer.stdout.strip_prefix(self.task.ack.as_slice())
                == Some(self.task.answers.as_slice()),
            "events_bytes",
        )?;
        Ok(answer.costs)
    }

    fn pairs(&self, wt: &Path, zy: &Path, meter: &Path) -> Result<Vec<Sample>> {
        self.paired(wt, || self.run(zy, meter))
    }
    fn paired(&self, wt: &Path, mut run: impl FnMut() -> Result<[u64; 2]>) -> Result<Vec<Sample>> {
        let mut rows = Vec::with_capacity(PAIRS);
        for j in 0..WARM + PAIRS {
            let order = (j + WARM) % 2;
            let (a, b) = if order == 0 {
                (launch::original(wt, &self.seed, &self.task)?, run()?)
            } else {
                let candidate = run()?;
                (launch::original(wt, &self.seed, &self.task)?, candidate)
            };
            if j >= WARM {
                rows.push((j - WARM, order, [a[0], a[1], b]));
            }
        }
        Ok(rows)
    }
}

pub(in crate::native::duel) fn collect(
    wt: &Path,
    zy: &Path,
    meter: &Path,
    heap: Option<&Path>,
) -> Result<Value> {
    let mut log = program::log();
    let (control, cuts) = corpus::exercise(Some((wt, zy)), Some(&mut log))?;
    let mut series = vec![];
    for part in 0..PARTS.len() {
        let e = Episode::new(part)?;
        let pairs = e
            .pairs(wt, zy, meter)
            .map_err(|err| format!("{err}/events_{part}"))?;
        series.push(json!([e.id, e.unit.msr, pairs]));
    }
    let witness = cuts.collect(zy, meter)?;
    let history = recovery::history::collect(recovery::history::FULL, &cuts, wt, zy, meter)?;
    let pick = recovery::history::collect(recovery::history::PICK, &cuts, wt, zy, meter)?;
    let [original, compact] = program::dual(wt, zy, meter, &log)?;
    let mut result = json!([
        hash(PROOF.1),
        control,
        series,
        witness,
        history,
        pick,
        original,
        recovery::history::collect(
            recovery::history::resume::ARM,
            &log.recovered,
            wt,
            zy,
            meter
        )?,
        compact,
        matrix::collect(wt, zy, meter)?
    ]);
    let rows = result.as_array_mut().ok_or("event_extension")?;
    if let Some(heap) = heap {
        rows.extend(snapshot::session::collect(wt, zy, meter, heap)?);
        rows.push(recovery::history::collect(
            recovery::history::join::ARM,
            &log.recovered,
            wt,
            zy,
            meter,
        )?);
    } else {
        rows.push(snapshot::collect(wt, zy, meter)?);
    }
    Ok(result)
}

pub(in crate::native::duel) fn aggregate(pairs: &Value) -> Result<Vec<Row>> {
    let samples: Vec<Sample> = serde_json::from_value(pairs.clone())?;
    let mut values = Vec::with_capacity(PAIRS);
    for (i, slot, [a, b, c]) in samples {
        check(!a.contains(&0) && !b.contains(&0), "events_cost")?;
        values.push([
            i as u64,
            slot as u64,
            a[0].checked_add(b[0]).ok_or("events_time")?,
            a[1].max(b[1]),
            c[0],
            c[1],
        ]);
    }
    Ok(values)
}

pub(super) fn replay(raw: &Value) -> Result<Vec<Value>> {
    let [model, control, series, extra @ ..] = raw.as_array().ok_or("events_raw")?.as_slice()
    else {
        return Err("events_raw".into());
    };
    let mut log = if extra.len() >= 6 {
        program::log()
    } else {
        windows::Log::default()
    };
    let (anchor, cuts) = if extra.len() >= 4 {
        corpus::exercise(None, Some(&mut log))?
    } else {
        corpus::controls(None)?
    };
    check(
        extra.len() <= 11 && *model == hash(PROOF.1) && *control == anchor,
        "events_evidence",
    )?;
    check(
        series.as_array().is_some_and(|v| v.len() == 2),
        "events_trials",
    )?;
    let mut rows = vec![
        json!([
            KEY,
            "contract",
            "wtn.add+snapshot",
            114,
            "prepared_input",
            "sum_elapsed_ns",
            "max_process_peak_B",
            "compile_separate",
            "equal_ack_rows_files",
            PAIRS,
            choice::LIMIT_BP,
            PROOF.0,
            model
        ]),
        json!([
            KEY,
            "corpus",
            [
                "batches",
                "accepted",
                "refused",
                "appended",
                "accepted_verb_bits",
                "trace"
            ],
            control
        ]),
        json!([
            KEY,
            "layout",
            [
                "seed_B",
                "append_B",
                "wt_read_B",
                "frame_B",
                "out_B",
                "prepare_ns",
                "writes",
                "positions",
                "visits"
            ],
            ["metric", "wtn", "candidate", "floor_milli"],
            ["min", "p50", "p95", "p99", "max", "spread_bp"]
        ]),
    ];
    let mut stages = vec![];
    for (part, name) in PARTS.into_iter().enumerate() {
        let e = Episode::new(part)?;
        let record = &series[part];
        check(
            record.as_array().is_some_and(|a| a.len() == 3)
                && record[0] == e.id
                && record[1].as_u64().is_some_and(|ns| ns > 0)
                && record[2].as_array().is_some_and(|a| a.len() == PAIRS),
            "events_case",
        )?;
        let values = aggregate(&record[2])?;
        let m = choice::assess(&values).ok_or("events_pairs")?;
        let [positions, visits] = e.unit.shape;
        rows.push(json!([
            KEY,
            name,
            e.id,
            [
                e.seed.len(),
                e.unit.statements.len(),
                e.task.reads.len(),
                e.unit.frame.len(),
                e.task.ack.len() + e.task.answers.len(),
                record[1],
                e.unit.writes,
                positions,
                visits
            ],
            format!("/ledger/raw/phase/3/2/{part}/2")
        ]));
        for i in 0..2 {
            rows.push(json!([
                KEY,
                name,
                114,
                m["metrics"][i],
                m["baseline"][i],
                m["candidate"][i],
                m["ratio_milli"][i]
            ]));
        }
        rows.push(json!([
            KEY,
            name,
            114,
            m["eligible"],
            m["reasons"],
            m["speed_1000x"],
            m["memory_1000x"]
        ]));
        stages.push(m);
    }
    rows.insert(
        0,
        json!([KEY, "route", route(114, "wtn.add+snapshot", &stages)]),
    );
    if let Some(record) = extra.first() {
        rows.extend(cuts.replay(record)?);
        if let Some(h) = extra.get(1) {
            rows.extend(recovery::history::replay(
                recovery::history::FULL,
                &cuts,
                h,
            )?);
            if let Some(selected) = extra.get(2) {
                rows.extend(recovery::history::replay(
                    recovery::history::PICK,
                    &cuts,
                    selected,
                )?);
            }
        }
    }
    if let Some(record) = extra.get(3) {
        rows.extend(windows::replay(record, &log.trace, control)?);
    }
    if let Some(record) = extra.get(4) {
        rows.extend(recovery::history::replay(
            recovery::history::resume::ARM,
            &log.recovered,
            record,
        )?);
    }
    if let Some(record) = extra.get(5) {
        rows.extend(program::replay(&extra[3], record, &log, control)?);
    }
    if let Some(record) = extra.get(6) {
        rows.extend(matrix::replay(record)?);
    }
    if let Some(record) = extra.get(7) {
        rows.extend(snapshot::replay(record)?);
        if let Some(stage) = extra.get(8) {
            rows.extend(snapshot::stage::replay(record, stage)?);
            if let Some(session) = extra.get(9) {
                rows.extend(snapshot::session::replay(record, stage, session)?);
            }
        }
    }
    if let Some(record) = extra.get(10) {
        rows.extend(recovery::history::replay(
            recovery::history::join::ARM,
            &log.recovered,
            record,
        )?);
    }
    Ok(rows)
}

pub(in crate::native) fn probe() -> Result<Value> {
    super::super::rules::prove()?;
    let raw = collect(
        &path("WTN")?,
        &path("ZYME_BRIDGE")?,
        &path("ZYME_METER")?,
        None,
    )?;
    Ok(
        json!({"pages":replay(&raw)?,"raw":raw,"dispatch":false,"retry":false,"authority":[],"promote":false}),
    )
}
