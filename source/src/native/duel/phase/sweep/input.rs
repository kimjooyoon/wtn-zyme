use super::*;
use sha2::{Digest, Sha256};
use std::{fmt::Write, time::Instant};
use wtn_zyme::book::phase::sweep::{FRAME, MAX_REPLY, Sweep, seal};

pub(super) const SPECS: [[i32; 4]; 2] = [[61440, 4096, -512, 121], [0, 32768, 64, 513]];
pub(super) struct Input {
    pub batch: Vec<u8>,
    pub frame: Vec<u8>,
    pub tag: String,
    pub answer: Vec<u8>,
    pub identity: Value,
    pub compile_ns: u64,
    dictionary: String,
    windows: Vec<std::ops::Range<usize>>,
}

fn ledger(index: usize) -> Result<(Vec<u8>, Vec<[usize; 2]>)> {
    let mut text = String::from("deposit a0 1000000\n");
    let mut sums = vec![[0, 0]; 65537];
    for i in 0..[256, 1024][index] {
        let id = (i * [257, 197][index] + index * 65535) % 65536;
        writeln!(text, "offer c{id} a0 20")?;
        let cancelled = i % 7 < 2;
        if cancelled {
            writeln!(text, "cancel c{id} a0")?
        }
        sums[id + 1][usize::from(cancelled)] = 1;
    }
    let mut prefix = [0, 0];
    for row in &mut sums {
        prefix[0] += row[0];
        prefix[1] += row[1];
        *row = prefix;
    }
    Ok((text.into_bytes(), sums))
}

pub(super) fn code(batch: &[u8], spec: [i32; 4]) -> Result<(Value, Vec<u8>, u64)> {
    let pin = hash(batch);
    let mut agent = wtn_zyme::Agent::open(None).map_err(|_| "sweep_agent")?;
    let request = json!([64, 126, pin, spec, MAX_REPLY]);
    let start = Instant::now();
    let compiled = agent.request(&request).map_err(|_| "sweep_compile")?;
    let ns = u64::try_from(start.elapsed().as_nanos())?;
    let raw = hex::decode(compiled[5].as_str().ok_or("sweep_wire")?)?;
    let tag = seal(&raw);
    let plan = Sweep::open(&raw, &tag).map_err(|_| "sweep_open")?;
    check(
        compiled
            == json!([
                64,
                126,
                [spec, plan.bounds(), plan.cost(), MAX_REPLY],
                FRAME,
                hex::encode(tag),
                hex::encode(&raw),
                false
            ])
            && pin == hex::encode(plan.revision())
            && plan.limit() == MAX_REPLY
            && plan.positions() == (spec[1] * spec[3]) as usize,
        "sweep_contract",
    )?;
    Ok((compiled, raw, ns))
}

impl Input {
    pub fn new(index: usize) -> Result<Self> {
        let spec = *SPECS.get(index).ok_or("sweep_subject")?;
        Self::prepare(index, &[spec], false)
    }

    pub fn mixed(index: usize) -> Result<Self> {
        Self::prepare(index, super::batch::spec(index)?, true)
    }

    fn prepare(index: usize, runs: &[[i32; 4]], mixed: bool) -> Result<Self> {
        let (batch, sums) = ledger(index)?;
        let (compiled, frame, compile_ns) = if mixed {
            super::batch::compile(&batch, runs)?
        } else {
            code(&batch, runs[0])?
        };
        let mut dictionary = String::with_capacity(7 * 65536);
        let mut offsets = Vec::with_capacity(65537);
        for i in 0..65536 {
            offsets.push(dictionary.len());
            write!(dictionary, " c{i}")?;
        }
        offsets.push(dictionary.len());
        let mut windows = vec![];
        let mut answers = Vec::new();
        let mut min = 65536;
        let mut max = 0;
        for &[start, width, step, rows] in runs {
            for i in 0..rows {
                let lo = usize::try_from(start + i * step)?;
                let end = lo + width as usize;
                min = min.min(lo);
                max = max.max(end - 1);
                windows.push(offsets[lo]..offsets[end]);
                let offered = sums[end][0] - sums[lo][0];
                let cancelled = sums[end][1] - sums[lo][1];
                let missing = width as usize - offered - cancelled;
                check(offered > 0 && cancelled > 0 && missing > 0, "sweep_buckets")?;
                serde_json::to_writer(
                    &mut answers,
                    &json!({"counts":{"cancelled":cancelled,"missing":missing,"offered":offered},"day":0}),
                )?;
                answers.push(10);
            }
        }
        let expected = if mixed {
            super::batch::cost(runs)
        } else if index == 0 {
            [7744, 1984, 495616, 126976, 120]
        } else {
            [262656, 1536, 16809984, 98304, 512]
        };
        check(
            compiled[2][1] == json!([min, max]) && compiled[2][2] == json!(expected),
            "sweep_cost",
        )?;
        let tag = compiled[4].as_str().ok_or("sweep_tag")?.to_string();
        let spec = if mixed { json!(runs) } else { json!(runs[0]) };
        let mut job = Self {
            batch,
            frame,
            tag,
            answer: answers,
            identity: Value::Null,
            compile_ns,
            dictionary,
            windows,
        };
        let mut digest = Sha256::new();
        let mut bytes = 0;
        for part in job.parts() {
            digest.update(part);
            bytes += part.len();
        }
        job.identity = json!([
            spec,
            [min, max],
            expected,
            [bytes, job.frame.len(), job.answer.len(), job.batch.len()],
            hash(&job.batch),
            job.tag,
            hex::encode(digest.finalize()),
            hash(&job.answer),
            hash(&serde_json::to_vec(&compiled)?)
        ]);
        Ok(job)
    }

    pub fn parts(&self) -> Vec<&[u8]> {
        let mut slices: Vec<&[u8]> = Vec::with_capacity(self.windows.len() * 3);
        for r in &self.windows {
            slices.push(b"phase_counts");
            slices.push(&self.dictionary.as_bytes()[r.clone()]);
            slices.push(b"\n");
        }
        slices
    }
}

pub(super) fn identity(i: usize) -> Result<&'static Value> {
    static IDS: [std::sync::OnceLock<Value>; 2] = [const { std::sync::OnceLock::new() }; 2];
    let cell = IDS.get(i).ok_or("sweep_id")?;
    if let Some(value) = cell.get() {
        return Ok(value);
    }
    let value = Input::new(i)?.identity;
    Ok(cell.get_or_init(|| value))
}
