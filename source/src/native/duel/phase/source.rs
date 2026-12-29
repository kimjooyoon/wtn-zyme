use super::*;
use wtn_zyme::book::phase::source::{self, Literal};
#[cfg(test)]
mod tests;
pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/phase/source.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/phase_source.smt2",
    include_bytes!("../../../../../proof/ledger/phase_source.smt2"),
);
const KEY: &str = "phase_source";
pub(crate) const LINKS: [(&str, &str); 4] = [
    ("wtn-zyme#phase_source", FILE),
    ("wtn-zyme#wtn_phase_source", FILE),
    ("wtn-zyme#wtn_phase_literal", FILE),
    ("wtn-zyme#phase_source_costs", FILE),
];
pub(crate) const PATHS: [&str; 10] = [
    PROOF.0,
    "src/book/phase/source.rs",
    "src/book/phase/source/tests.rs",
    "bridge/src/native/matched/phase/sweep/selectors.rs",
    "source/src/native/duel/phase/source.rs",
    "source/src/native/duel/phase/source/tests.rs",
    "source/src/native/duel/columns/samples/source.rs",
    "src/agent/context/calls/policy/tranche/phase/source.rs",
    "tests/capabilities/phase/source.rs",
    "src/book/phase/render.rs",
];
pub(in crate::native::duel) const CASES: [&str; 8] = [
    "counts_train",
    "counts_holdout",
    "phases_train",
    "phases_holdout",
    "runs_train",
    "runs_holdout",
    "mixed_train",
    "mixed_holdout",
];

fn header() -> Value {
    json!([
        hash(PROOF.1),
        hash(include_bytes!("source.rs")),
        hash(include_bytes!("../../../../../src/book/phase/source.rs")),
        hash(include_bytes!("../../../../../src/book/phase/pack.rs")),
        hash(include_bytes!("../../../../../src/book/phase/render.rs")),
        hash(include_bytes!(
            "../../../../../bridge/src/native/matched/phase/sweep.rs"
        )),
        hash(include_bytes!("../../../../../bridge/src/main.rs")),
        hash(include_bytes!("../launch.rs"))
    ])
}

pub(super) struct Trial {
    pin: String,
    source: String,
    identity: Value,
    samples: Vec<[u64; 2]>,
}

fn identity(task: &Task) -> Result<Value> {
    let pin = hash(&task.batch);
    let text = std::str::from_utf8(&task.reads)?;
    let q = json!([64, 140, pin, text, 2 * source::MAX_FRAME]);
    let v = wtn_zyme::Agent::open(None)
        .map_err(|_| "source_agent")?
        .request(&q)
        .map_err(|_| "source_receipt")?;
    let n = text
        .lines()
        .map(|s| s.split_ascii_whitespace().skip(1).count())
        .sum::<usize>();
    check(
        v[0] == 64
            && v[1] == 140
            && v[2][0] == task.reads.len()
            && v[2][2] == n
            && v[3] == hash(&task.reads)
            && v[4][5].is_string()
            && v[4][6] == false
            && v[5] == false,
        "source_identity",
    )?;
    Ok(json!([
        v[2],
        pin,
        v[3],
        v[4][1],
        v[4][3],
        v[4][4],
        hash(&serde_json::to_vec(&v)?),
        hash(&task.answers),
        task.answers.len()
    ]))
}

impl Trial {
    pub(super) fn new(task: &Task) -> Result<Self> {
        let identity = identity(task)?;
        Ok(Self {
            pin: hash(&task.batch),
            source: hash(&task.reads),
            identity,
            samples: Vec::with_capacity(PAIRS + WARM),
        })
    }
    pub(super) fn time(&mut self, task: &Task, zy: &Path, meter: &Path) -> Result<()> {
        let root = launch::fresh(&task.batch)?;
        let mut cmd = Command::new(meter);
        cmd.arg(zy)
            .arg("140")
            .arg(&root.0)
            .arg(&self.pin)
            .arg(&self.source)
            .args(["0", "65535", "98304", "1048576"]);
        let out = launch::isolated(cmd, &root.0, &task.reads, task.answers.len())?;
        launch::image(&root.0, &task.batch)?;
        check(out.stdout == task.answers, "source_reply")?;
        self.samples.push(out.costs);
        Ok(())
    }
    pub(super) fn finish(self, p: &Prepared, other: &[Row]) -> Result<Value> {
        check(
            self.identity[3] == 112
                && self.identity[5] == p.tag
                && self.samples.len() == WARM + PAIRS
                && other.len() == PAIRS,
            "source_frame",
        )?;
        let rows: Vec<Row> = self.samples[WARM..]
            .iter()
            .zip(other)
            .map(|(&[ns, rss], r)| [r[0], r[1], r[2], r[3], ns, rss])
            .collect();
        Ok(json!([self.identity, 140, rows]))
    }
}

pub(super) fn mixed(i: usize) -> Result<Task> {
    use std::fmt::Write;
    let batch = b"deposit a0 100\noffer c0 a0 20\noffer c1 a0 20\ncancel c0 a0\nday\n".to_vec();
    let mut ids = String::new();
    let mut words = vec![];
    for k in 0..[1101, 32768][i] {
        let id = [0u16, 65535, 1, 0, 1, 8, 65535, 1, 1, 65535, 0][k % 11];
        write!(ids, " c{id}")?;
        words.push(id);
    }
    let reads = format!("phase_counts{ids}\nphases{ids}\nphase_runs{ids}\n").into_bytes();
    let pin = hex::decode(hash(&batch))?
        .try_into()
        .map_err(|_| "mixed_pin")?;
    let src = hex::decode(hash(&reads))?
        .try_into()
        .map_err(|_| "mixed_digest")?;
    let (tag, bytes) = source::compile(&pin, &reads)
        .map_err(|_| "mixed_compile")?
        .release(&src)
        .map_err(|_| "mixed_source")?;
    let view = Literal::open(&bytes, &tag).map_err(|_| "mixed_literal")?;
    check(
        view.revision() == pin
            && view.bounds() == [0, 65535]
            && view.reads() == 3 * words.len()
            && bytes[35..]
                .as_chunks::<2>()
                .0
                .iter()
                .copied()
                .map(u16::from_le_bytes)
                .eq(words),
        "mixed_order",
    )?;
    let answers = view
        .render(1, |id| match id {
            0 => Some("cancelled"),
            1 => Some("offered"),
            _ => None,
        })
        .map_err(|_| "mixed_render")?;
    Ok(Task {
        batch,
        reads,
        answers,
        ack: vec![],
    })
}

pub(super) fn record(mut rows: Vec<Value>, wt: &Path, zy: &Path, meter: &Path) -> Result<Value> {
    for i in 0..2 {
        let job = mixed(i)?;
        let mut trial = Trial::new(&job)?;
        let mut pairs = Vec::with_capacity(PAIRS);
        for j in 0..WARM + PAIRS {
            let order = (j + WARM) % 2;
            if order == 1 {
                trial.time(&job, zy, meter)?
            }
            let [a, b] = job.run(wt, 1)?;
            if order == 0 {
                trial.time(&job, zy, meter)?
            }
            let [c, d] = trial.samples[j];
            if j >= WARM {
                pairs.push([(j - WARM) as u64, order as u64, a, b, c, d])
            }
        }
        rows.push(json!([trial.identity, 140, pairs]));
    }
    Ok(json!([header(), rows]))
}

pub(super) fn replay(raw: &Value, shared: &[Value]) -> Result<Vec<Value>> {
    check(
        raw.as_array().is_some_and(|a| a.len() == 2)
            && raw[0] == header()
            && raw[1].as_array().is_some_and(|a| a.len() == CASES.len())
            && shared.len() == 6,
        "source_header",
    )?;
    let mut pages = vec![json!([
        KEY,
        "scope",
        ["WTN.snapshot", 140],
        "same_stdin",
        "warm_files_cold_process",
        "read_compile_verify_render",
        "elapsed_ns_peak_rss_B",
        PAIRS,
        WARM,
        choice::LIMIT_BP,
        PROOF.0,
        raw[0][0]
    ])];
    let mut results = vec![];
    for (i, name) in CASES.into_iter().enumerate() {
        let case = &raw[1][i];
        check(
            case.as_array().is_some_and(|a| a.len() == 3) && case[1] == 140,
            "source_fields",
        )?;
        let pairs: Vec<Row> = serde_json::from_value(case[2].clone())?;
        check(pairs.len() == PAIRS, "source_pairs")?;
        let id = &case[0];
        let prior = if i < 6 {
            let p = Prepared::new(1 << (i / 2), i % 2)?;
            let before: Vec<Row> = serde_json::from_value(shared[i][2].clone())?;
            check(
                *id == identity(&p.task)?
                    && id[3] == 112
                    && id[5] == p.tag
                    && shared[i][0] == hash(&serde_json::to_vec(&p.id)?)
                    && before.len() == PAIRS
                    && before.iter().zip(&pairs).all(|(a, b)| a[..4] == b[..4]),
                "source_shared",
            )?;
            Some(format!("/ledger/raw/phase/1/{i}/2"))
        } else {
            check(
                *id == identity(&mixed(i - 6)?)? && id[3] == 141,
                "source_mixed",
            )?;
            None
        };
        let m = choice::assess(&pairs).ok_or("source_samples")?;
        pages.push(json!([
            KEY,
            name,
            "input_B_mask_reads",
            id[0],
            "op_frame_reply_B",
            id[3],
            id[4],
            id[8]
        ]));
        pages.push(json!([
            KEY,
            name,
            "revision_source_seal_receipt_reply",
            id[1],
            id[2],
            id[5],
            id[6],
            id[7]
        ]));
        for j in 0..2 {
            pages.push(json!([
                KEY,
                name,
                m["metrics"][j],
                m["baseline"][j],
                m["candidate"][j],
                m["ratio_milli"][j]
            ]));
        }
        pages.push(json!([
            KEY,
            name,
            "pairs",
            format!("/ledger/raw/phase/18/1/{i}/2"),
            prior,
            m["eligible"],
            m["reasons"]
        ]));
        results.push(m);
        if i % 2 == 1 {
            pages.push(json!([
                KEY,
                (["phase_counts", "phases", "phase_runs", "mixed"][i / 2]),
                "route",
                route(140, "wtn.snapshot", &results)
            ]));
            results.clear();
        }
    }
    Ok(pages)
}
