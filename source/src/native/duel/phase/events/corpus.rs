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
    pub fn build(src: Value, ledger: &[u8], spans: &Value) -> Result<Self> {
        let mut agent = Agent::open(None).map_err(|_| "events_init")?;
        let (key, statements) = lifecycle::prepare(&mut agent, &src)?;
        let pin = hash(ledger);
        let approved = hash(&statements);
        let q = json!([64, 114, pin, key, src, [], 7, spans, 0]);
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
        c.arg("114").arg(dir).args(&self.words);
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

fn compare(wt: &Path, zy: &Path, seed: &[u8], post: &[u8], ok: bool, u: &Unit) -> Result<Vec<u8>> {
    let reference = launch::fresh(seed)?;
    let candidate = launch::fresh(seed)?;
    let ack = launch::run(wt, 0, &reference.0, &u.statements, 4096)?;
    let output = launch::capture(u.command(zy, &candidate.0), &candidate.0, &u.frame, 16384)?;
    launch::image(&reference.0, post)?;
    launch::image(&candidate.0, post)?;
    let receipt: Value = serde_json::from_slice(&ack.stdout)?;
    check(ack.stderr.is_empty(), "events_stderr")?;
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
    Ok(view.stdout)
}

pub(super) fn controls(bins: Option<(&Path, &Path)>) -> Result<(Value, recovery::Audit)> {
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
        let mut count = [0usize; 3];
        for (i, row) in rows.iter().enumerate() {
            let (ok, at) = if case == 5 {
                (row[1] == 0, 3)
            } else {
                (row[0] == 1, 1)
            };
            let tx = &array(row)?[at..];
            let unit = Unit::build(
                lifecycle::source(tx, ids, &schema)?,
                &ledger,
                &json!([[8, -1, 9, 1]]),
            )?;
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
            if let Some((wt, zy)) = bins {
                let view = compare(wt, zy, &ledger[..cut], &ledger, ok, &unit)
                    .map_err(|e| format!("{e}/case_{case}/{i}"))?;
                if ok {
                    views.push(view);
                }
            }
            if ok {
                tickets.push(unit.ticket);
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

pub(super) fn fixture(part: usize) -> Result<(Vec<u8>, Unit, Task)> {
    let bounds: Value = serde_json::from_slice(lifecycle::HISTORY)?;
    let schema: Value = serde_json::from_slice(lifecycle::SCHEMA)?;
    let ids = array(&bounds["ids"])?;
    let steps = array(&bounds["history"])?;
    let (index, spans) = match part {
        0 => (0, json!([[0, 1, 4096, 1]])),
        1 => (10, json!([[1023, -1, 1024, 32]])),
        _ => return Err("events_trial".into()),
    };
    let mut seed = vec![];
    let mut agent = Agent::open(None).map_err(|_| "events_seed")?;
    for step in &steps[..index] {
        if step[1] == 0 {
            let src = lifecycle::source(&array(step)?[3..], ids, &schema)?;
            seed.extend(lifecycle::prepare(&mut agent, &src)?.1);
        }
    }
    let step = &steps[index];
    let src = lifecycle::source(&array(step)?[3..], ids, &schema)?;
    let q = super::super::pack::selector(part)?;
    let inferred = agent
        .request(&json!([64, 123, q[1], 512]))
        .map_err(|_| "events_pack")?;
    check(inferred[4] == spans, "events_pack_frame")?;
    let unit = Unit::build(src, &seed, &q)?;
    let mut batch = seed.clone();
    batch.extend(&unit.statements);
    let opened = Batch::open(
        &unit.frame,
        &digest(&unit.words[0])?,
        &digest(&unit.words[1])?,
        &digest(&unit.words[2])?,
    )
    .map_err(|_| "events_trial_frame")?;
    let labels = array(&step[2])?
        .iter()
        .map(|idx| {
            let i = idx.as_u64().ok_or("events_idx")? as usize;
            bounds["states"][i].as_str().ok_or("events_state")
        })
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let answers = opened
        .reads
        .render(step[0].as_u64().ok_or("events_day")?, |id| {
            labels.get(id as usize).copied()
        })
        .map_err(|_| "events_view")?;
    let reads = unit.queries.clone();
    let ack = format!("{{\"added\":{}}}\n", unit.writes).into_bytes();
    Ok((
        seed,
        unit,
        Task {
            batch,
            reads,
            answers,
            ack,
        },
    ))
}
