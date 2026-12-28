use super::*;
use std::fmt::Write;
use std::time::Instant;
use wtn_zyme::{
    Agent,
    book::fused::events::{Batch, MAX_FRAME},
};
const CASES: &[u8] = include_bytes!("../../../../../../ecosystem/equivalence/cases.json");
const RECEIPTS: &[u8] = include_bytes!("../../../../../../ecosystem/equivalence/receipts.json");

pub(super) struct Unit {
    pub ticket: Value,
    pub frame: Vec<u8>,
    pub words: Vec<String>,
    pub msr: u64,
    pub statements: Vec<u8>,
    pub queries: Vec<u8>,
    pub writes: usize,
    pub verbs: u64,
    pub shape: [usize; 2],
}

fn digest(s: &str) -> Result<[u8; 32]> {
    let mut d = [0; 32];
    hex::decode_to_slice(s, &mut d)?;
    Ok(d)
}

impl Unit {
    pub fn build(
        src: &Value,
        ledger: &[u8],
        spans: &Value,
        ranges: Option<&[[i32; 4]]>,
    ) -> Result<Self> {
        let mut agent = Agent::open(None).map_err(|_| "events_init")?;
        let (key, statements) = lifecycle::prepare(&mut agent, src)?;
        let pin = hash(ledger);
        let approved = hash(&statements);
        let q = if let Some(spec) = ranges {
            json!([64, 128, pin, key, src, [], spec, 0])
        } else {
            json!([64, 114, pin, key, src, [], 7, spans, 0])
        };
        let start = Instant::now();
        let ready = agent.prepare_commit(&q).map_err(|_| "events_compile")?;
        let header = ready.header();
        let seal = header[1][3].as_str().ok_or("events_tag")?.to_owned();
        let frame = ready
            .release(&digest(&seal)?, MAX_FRAME)
            .map_err(|_| "events_release")?;
        let msr = start.elapsed().as_nanos().try_into()?;
        let ticket = agent
            .request(&json!([64, 117, ledger.len(), approved, q]))
            .map_err(|_| "cuts_compile")?;
        windows::verify_resume(&mut agent, ledger.len(), &approved, &q, &ticket)?;
        if let Some(spec) = ranges {
            let opened = wtn_zyme::book::fused::windows::Commit::open_windows(
                &frame,
                &digest(&pin)?,
                &digest(&seal)?,
                &digest(&approved)?,
            )
            .map_err(|_| "windows_open")?;
            let writes = opened.count;
            let verbs = opened.verbs;
            let shape = opened.reads.shape();
            let [lo, hi] = opened.reads.bounds();
            let bound = opened.reads.view_bound();
            let count = opened.reads.rows();
            let queries = windows::queries(spec)?;
            let [_, _, positions, visits, _] = super::super::sweep::batch::cost(spec);
            check(
                shape == [positions, visits]
                    && opened.statements.as_bytes() == statements
                    && count == spec.iter().map(|r| r[3] as usize).sum::<usize>()
                    && bound == 384 * count
                    && header
                        == json!([
                            64,
                            [128, 3, pin, seal],
                            [
                                writes,
                                verbs,
                                positions,
                                visits,
                                frame.len(),
                                [frame[4], count, lo, hi, bound]
                            ],
                            null,
                            false
                        ]),
                "windows_binding",
            )?;
            let words = vec![
                pin,
                seal,
                approved,
                verbs.to_string(),
                writes.to_string(),
                statements.len().to_string(),
                (opened.required_reads() | 16).to_string(),
                lo.to_string(),
                hi.to_string(),
                positions.to_string(),
                bound.to_string(),
            ];
            return Ok(Self {
                ticket,
                frame,
                words,
                msr,
                statements,
                queries,
                writes,
                verbs,
                shape,
            });
        }
        let batch = Batch::open(&frame, &digest(&pin)?, &digest(&seal)?, &digest(&approved)?)
            .map_err(|_| "events_open")?;
        let shape = batch.reads.shape();
        let [low, high] = batch.reads.bounds();
        let writes = batch.count;
        let verbs = batch.verbs;
        check(
            batch.statements.as_bytes() == statements
                && header
                    == json!([
                        64,
                        [114, 3, pin, seal],
                        [writes, verbs, shape[0], shape[1], frame.len()],
                        null,
                        false
                    ]),
            "events_binding",
        )?;
        let mut ids = String::new();
        for (id, weight) in batch.reads.segments() {
            for _ in 0..weight {
                write!(ids, " c{id}")?;
            }
        }
        let queries = QUERIES
            .map(|name| format!("{name}{ids}\n"))
            .join("")
            .into_bytes();
        let words = vec![
            pin,
            seal,
            approved,
            verbs.to_string(),
            writes.to_string(),
            statements.len().to_string(),
            (batch.required_reads() | 16).to_string(),
            low.to_string(),
            high.to_string(),
        ];
        Ok(Self {
            ticket,
            frame,
            words,
            msr,
            statements,
            queries,
            writes,
            verbs,
            shape,
        })
    }
    pub fn command(&self, bin: &Path, dir: &Path) -> Command {
        let mut c = Command::new(bin);
        c.arg(self.frame[0].to_string()).arg(dir).args(&self.words);
        c
    }
}

fn array(value: &Value) -> Result<&[Value]> {
    value
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| "events_schema".into())
}

struct Controls {
    passed: usize,
    refused: usize,
    written: usize,
    verbs: u64,
    trace: Vec<Value>,
}

fn compare(
    wt: &Path,
    zy: &Path,
    seed: &[u8],
    post: &[u8],
    ok: bool,
    u: &Unit,
    windows: Option<&Unit>,
) -> Result<(Vec<u8>, Vec<u8>)> {
    let reference = launch::fresh(seed)?;
    let candidate = launch::fresh(seed)?;
    let ack = launch::run(wt, 0, &reference.0, &u.statements, 4096)?;
    let output = launch::capture(u.command(zy, &candidate.0), &candidate.0, &u.frame, 16384)?;
    launch::image(&reference.0, post)?;
    launch::image(&candidate.0, post)?;
    let receipt: Value = serde_json::from_slice(&ack.stdout)?;
    check(ack.stderr.is_empty(), "events_stderr")?;
    let counts = if let Some(other) = windows {
        windows::compare((wt, zy), &reference.0, seed, post, ok, other, &ack.stdout)?
    } else {
        vec![]
    };
    let view = launch::run(wt, 1, &reference.0, &u.queries, 8192)?;
    check(
        view.status.success() && view.stderr.is_empty(),
        "events_snapshot",
    )?;
    if ok {
        check(
            ack.status.success()
                && receipt["added"] == u.writes
                && output.status.success()
                && output.stderr.is_empty()
                && output.stdout.strip_prefix(ack.stdout.as_slice())
                    == Some(view.stdout.as_slice()),
            "events_commit",
        )?;
    } else {
        let number = receipt["statement"].as_u64().unwrap_or(1);
        check(
            ack.status.code() == Some(1)
                && receipt["error"].is_string()
                && receipt.get("added").is_none()
                && number > 0
                && number <= u.writes as u64
                && output.status.code() == Some(1)
                && output.stdout == ack.stdout
                && output.stderr.is_empty(),
            "events_rollback",
        )?;
    }
    let read = json!([64, 112, hash(post), 7, [[8, -1, 9, 1]], 1024]);
    let reply = Agent::open(None)
        .map_err(|_| "events_read")?
        .request(&read)
        .map_err(|_| "events_112")?;
    let frame = hex::decode(reply[5].as_str().ok_or("events_read_frame")?)?;
    let actual = lifecycle::snapshot(zy, &candidate.0, &frame, 8192)?;
    check(
        actual.status.success() && actual.stderr.is_empty() && actual.stdout == view.stdout,
        "events_reopen",
    )?;
    recovery::single(zy, &candidate.0, post, &u.ticket, ok)?;
    launch::image(&candidate.0, post)?;
    Ok((view.stdout, counts))
}

pub(super) fn controls(bins: Option<(&Path, &Path)>) -> Result<(Value, recovery::Audit)> {
    exercise(bins, None)
}

pub(super) fn exercise(
    bins: Option<(&Path, &Path)>,
    mut records: Option<&mut windows::Log>,
) -> Result<(Value, recovery::Audit)> {
    let mut audit = recovery::Audit::default();
    let cases: Value = serde_json::from_slice(CASES)?;
    let expected: Value = serde_json::from_slice(RECEIPTS)?;
    let bounds: Value = serde_json::from_slice(lifecycle::HISTORY)?;
    let schema: Value = serde_json::from_slice(lifecycle::SCHEMA)?;
    let mut facts = Controls {
        passed: 0,
        refused: 0,
        written: 0,
        verbs: 0,
        trace: vec![],
    };
    let probe = array(&cases[5][4][0])?;
    let legacy = lifecycle::source(&probe[1..], &[], &schema)?;
    let mut agent = Agent::open(None).map_err(|_| "events_legacy")?;
    check(agent.request(&json!([45, legacy])).is_err(), "events_ascii")?;
    for case in 0..=5 {
        let (rows, ids) = if case == 5 {
            (array(&bounds["history"])?, array(&bounds["ids"])?)
        } else {
            (array(&cases[case][4])?, &[][..])
        };
        let mut ledger = vec![];
        let mut tickets = vec![];
        let mut views = vec![];
        let mut stages = vec![];
        let mut count = [0usize; 3];
        for (i, row) in rows.iter().enumerate() {
            let (ok, at) = if case == 5 {
                (row[1] == 0, 3)
            } else {
                (row[0] == 1, 1)
            };
            let tx = &array(row)?[at..];
            let src = lifecycle::source(tx, ids, &schema)?;
            let unit = Unit::build(&src, &ledger, &json!([[8, -1, 9, 1]]), None)?;
            let extra = if let Some(log) = records.as_deref_mut() {
                let other = Unit::build(&src, &ledger, &Value::Null, Some(windows::control(i)))?;
                check(
                    other.frame[4] == 126 + (i % 2) as u8
                        && other.ticket[2] != unit.ticket[2]
                        && other.statements == unit.statements
                        && other.verbs == unit.verbs
                        && other.writes == unit.writes,
                    "windows_payload",
                )?;
                log.trace.push(json!([
                    case,
                    i,
                    ok,
                    hash(&other.frame),
                    hash(&other.queries),
                    other.words,
                    other.ticket[2]
                ]));
                Some(other)
            } else {
                None
            };
            let cut = ledger.len();
            if ok {
                ledger.extend(&unit.statements);
                count[0] += 1;
                count[2] += unit.writes;
                facts.verbs |= unit.verbs;
            } else {
                count[1] += 1;
            }
            let id = hash(&unit.frame);
            let mut counts = vec![];
            if let Some((wt, zy)) = bins {
                let (view, projection) =
                    compare(wt, zy, &ledger[..cut], &ledger, ok, &unit, extra.as_ref())
                        .map_err(|e| format!("{e}/case_{case}/{i}"))?;
                if ok {
                    views.push(view);
                    counts = projection;
                }
            }
            if ok {
                tickets.push(unit.ticket);
                if let Some(window) = extra {
                    stages.push((i, window.ticket, counts));
                }
            }
            facts
                .trace
                .push(json!([case, i, id, hash(&ledger), ok, unit.words]));
        }
        if case < 5 {
            let r = &expected[case];
            check(
                r[0] == case
                    && r[1] == count[0]
                    && r[2] == count[1]
                    && r[3] == count[2]
                    && r[5] == ledger.len()
                    && r[6] == hash(&ledger),
                "events_ledger_receipt",
            )?;
        } else {
            check(count == [13, 4, 45], "events_history")?;
        }
        audit.push(&ledger, tickets, views, bins.map(|(_, z)| z))?;
        if let Some(log) = records.as_deref_mut() {
            log.recovered.stages(&ledger, stages)?;
        }
        facts.passed += count[0];
        facts.refused += count[1];
        facts.written += count[2];
    }
    check(facts.verbs == (1 << 19) - 1, "events_coverage")?;
    Ok((
        json!([
            facts.trace.len(),
            facts.passed,
            facts.refused,
            facts.written,
            facts.verbs,
            hash(&serde_json::to_vec(&facts.trace)?)
        ]),
        audit,
    ))
}

mod fixture;
pub(super) use fixture::fixture;
