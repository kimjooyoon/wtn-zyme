use super::*;
use crate::native::duel::{SCOPE, fused, path, scatter};
use std::time::Instant;
use wtn_zyme::{
    Agent,
    book::{fused::Pending, post},
};
#[cfg(test)]
mod tests;

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/phase/commit.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/phase_commit.smt2",
    include_bytes!("../../../../../proof/ledger/phase_commit.smt2"),
);
type Cost = [u64; 2];
type Sample = (usize, usize, [Cost; 5]);
const KEY: &str = "phase_commit";
const PARTS: [&str; 2] = ["train", "holdout"];
struct Case {
    seed: Vec<u8>,
    scan: Prepared,
    pin: String,
    tag: String,
    frame: Vec<u8>,
    id: String,
    prep_ns: u64,
}

impl Case {
    fn new(trial: usize) -> Result<Self> {
        let mut scan = Prepared::new(7, trial)?;
        let task = &mut scan.task;
        let seed = match trial {
            0 => vec![],
            1 => task
                .batch
                .split_inclusive(|b| *b == 10)
                .take(102)
                .flatten()
                .copied()
                .collect(),
            _ => return Err("phase_commit_trial".into()),
        };
        let pin = hash(&seed);
        let delta = task
            .batch
            .strip_prefix(seed.as_slice())
            .ok_or("phase_commit_delta")?;
        let writes = std::str::from_utf8(delta)?
            .lines()
            .map(|line| post::input::decode(line).ok_or("phase_statement"))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let n = writes.len();
        task.ack = format!("{{\"added\":{n}}}\n").into_bytes();
        let req = json!([64, 113, pin, writes, 7, pack::selector(trial)?, 0]);
        let agent = Agent::open(None).map_err(|_| "phase_agent")?;
        let start = Instant::now();
        let approved = agent.prepare_commit(&req).map_err(|_| "phase_prepare")?;
        let meta = approved.header();
        let tag = meta[1][3].as_str().ok_or("phase_tag")?.to_owned();
        let mut digest = [0; 32];
        hex::decode_to_slice(&tag, &mut digest)?;
        let frame = approved
            .release(&digest, wtn_zyme::book::fused::PHASE_LIMIT)
            .map_err(|_| "phase_release")?;
        let prep_ns = start.elapsed().as_nanos().try_into()?;
        let mut rev = [0; 32];
        hex::decode_to_slice(&pin, &mut rev)?;
        let mut header = vec![];
        let mut pending = Pending::start_phase(frame.as_slice(), &mut header, &rev, &digest)
            .map_err(|_| "phase_pending")?;
        check(
            pending.by_ref().eq(writes.iter().copied().map(Ok)),
            "phase_events",
        )?;
        let reads = pending.verify_phase().map_err(|_| "phase_plan")?;
        let debit = writes.iter().map(|e| e[3]).sum::<u64>();
        let [positions, visits] = reads.shape();
        check(
            meta == json!([
                64,
                [113, 3, pin, tag],
                [n, debit, positions, visits, frame.len()],
                null,
                false
            ]) && reads.revision() == rev
                && header[6..9] == scan.frame[..3]
                && header[41..] == scan.frame[35..],
            "phase_metadata",
        )?;
        let id = hash(&serde_json::to_vec(&(
            &scan.id,
            &meta,
            hash(delta),
            hash(&task.ack),
            hash(&frame),
            SCOPE,
        ))?);
        Ok(Self {
            seed,
            scan,
            pin,
            tag,
            frame,
            id,
            prep_ns,
        })
    }

    fn command(&self, zy: &Path, root: &Path, scope: [u64; 10]) -> Command {
        let mut cmd = Command::new(zy);
        cmd.arg("113")
            .arg(root)
            .arg(&self.pin)
            .arg(&self.tag)
            .args(scope.map(|n| n.to_string()));
        cmd
    }

    fn controls(&self, zy: &Path) -> Result<()> {
        for (kind, code) in [18, 18, 31, 19, 25].into_iter().enumerate() {
            let mut scope = SCOPE;
            let mut frame = self.frame.clone();
            let mut before = self.seed.as_slice();
            match kind {
                0 => scope[0] &= !2,
                1 => scope[9] = 1,
                2 => frame[9] ^= 1,
                3 => before = &self.scan.task.batch,
                _ => frame.push(0),
            }
            let dir = launch::fresh(before)?;
            let cmd = self.command(zy, &dir.0, scope);
            let output = launch::capture(cmd, &dir.0, &frame, 128)?;
            launch::image(&dir.0, before)?;
            check(
                output.status.code() == Some(1)
                    && output.stdout.is_empty()
                    && output.stderr.starts_with(format!("[-1,{code},").as_bytes())
                    && output.stderr.ends_with(b"]\n"),
                "phase_atomic",
            )?;
        }
        Ok(())
    }

    fn bridge(&self, zy: &Path, meter: &Path, split: bool) -> Result<[Cost; 2]> {
        let dir = launch::fresh(&self.seed)?;
        let task = &self.scan.task;
        let (child, data, cap) = if split {
            (
                launch::scoped(zy, 72, &dir.0, &self.pin, &SCOPE),
                &task.batch[self.seed.len()..],
                task.ack.len(),
            )
        } else {
            (
                self.command(zy, &dir.0, SCOPE),
                self.frame.as_slice(),
                task.ack.len() + task.answers.len(),
            )
        };
        let mut cmd = Command::new(meter);
        cmd.arg(child.get_program()).args(child.get_args());
        let out = launch::isolated(cmd, &dir.0, data, cap)?;
        launch::image(&dir.0, &task.batch)?;
        if split {
            check(out.stdout == task.ack, "phase_add")?;
            Ok([out.costs, self.scan.run_at(zy, meter, &dir.0)?])
        } else {
            check(
                out.stdout.strip_prefix(task.ack.as_slice()) == Some(task.answers.as_slice()),
                "phase_result",
            )?;
            Ok([out.costs, [0; 2]])
        }
    }

    fn measure(&self, wt: &Path, zy: &Path, meter: &Path) -> Result<Vec<Sample>> {
        self.controls(zy)?;
        let mut samples = Vec::with_capacity(PAIRS);
        for j in 0..WARM + PAIRS {
            let slot =
                (j + scatter::ORDER.len() - WARM % scatter::ORDER.len()) % scatter::ORDER.len();
            let mut costs = [[0; 2]; 5];
            for arm in scatter::ORDER[slot] {
                match arm {
                    0 => costs[..2].copy_from_slice(&launch::original(
                        wt,
                        &self.seed,
                        &self.scan.task,
                    )?),
                    1 => costs[2..4].copy_from_slice(&self.bridge(zy, meter, true)?),
                    _ => costs[4] = self.bridge(zy, meter, false)?[0],
                }
            }
            if j >= WARM {
                samples.push((j - WARM, slot, costs))
            }
        }
        Ok(samples)
    }
}

fn scores(data: &Value) -> Result<[Value; 2]> {
    let samples: Vec<Sample> = serde_json::from_value(data.clone())?;
    let mut combined = Vec::with_capacity(PAIRS);
    for (j, slot, [a, b, c, d, e]) in samples {
        check(!c.contains(&0) && !d.contains(&0), "phase_split_cost")?;
        let split = [
            c[0].checked_add(d[0]).ok_or("phase_elapsed")?,
            c[1].max(d[1]),
        ];
        combined.push((j, slot, [a, b, split, e]));
    }
    fused::summarize(&combined)
}

pub(in crate::native::duel) fn collect(wt: &Path, zy: &Path, meter: &Path) -> Result<Value> {
    let states = lifecycle::verify(Some((wt, zy)))?;
    let mut data = vec![];
    for trial in 0..PARTS.len() {
        let case = Case::new(trial)?;
        let samples = case.measure(wt, zy, meter)?;
        data.push(json!([case.id, case.scan.ns, case.prep_ns, samples]));
    }
    Ok(json!([hash(PROOF.1), states, data]))
}

pub(super) fn replay(v: &Value) -> Result<Vec<Value>> {
    let [proof, states, series] = v.as_array().ok_or("phase_records")?.as_slice() else {
        return Err("phase_records".into());
    };
    check(
        *proof == hash(PROOF.1) && *states == lifecycle::verify(None)?,
        "phase_evidence",
    )?;
    let series = series
        .as_array()
        .filter(|v| v.len() == 2)
        .ok_or("phase_stages")?;
    let mut pages = vec![
        json!([
            KEY,
            "contract",
            "wtn.add+snapshot",
            [72, 112],
            113,
            "prepared_input",
            "sum_elapsed_ns",
            "max_process_peak_B",
            "compile_separate",
            "equal_ack_rows_files",
            PAIRS,
            choice::LIMIT_BP,
            PROOF.0,
            proof
        ]),
        json!([
            KEY,
            "history",
            [
                "checkpoints",
                "appended",
                "rejected",
                "phases",
                "query_lines",
                "stale",
                "stdout_B",
                "trace"
            ],
            states
        ]),
        json!([
            KEY,
            "layout",
            [
                "seed_B",
                "append_B",
                "wt_read_B",
                "split_read_B",
                "commit_B",
                "out_B",
                "compile_read_ns",
                "compile_commit_ns",
                "writes",
                "positions",
                "visits"
            ],
            ["metric", "wtn", "candidate", "floor_milli"],
            ["min", "p50", "p95", "p99", "max", "spread_bp"]
        ]),
    ];
    let mut results = vec![];
    for (trial, part) in PARTS.into_iter().enumerate() {
        let case = Case::new(trial)?;
        let row = &series[trial];
        check(
            row.as_array().is_some_and(|r| r.len() == 4)
                && row[0] == case.id
                && [1, 2]
                    .iter()
                    .all(|i| row[*i].as_u64().is_some_and(|n| n > 0))
                && row[3].as_array().is_some_and(|r| r.len() == PAIRS),
            "phase_case",
        )?;
        let task = &case.scan.task;
        pages.push(json!([
            KEY,
            part,
            case.id,
            [
                case.seed.len(),
                task.batch.len() - case.seed.len(),
                task.reads.len(),
                case.scan.frame.len(),
                case.frame.len(),
                task.ack.len() + task.answers.len(),
                row[1],
                row[2],
                task.batch[case.seed.len()..]
                    .iter()
                    .filter(|&&b| b == 10)
                    .count(),
                case.scan.id[0][1],
                case.scan.id[0][2]
            ],
            format!("/ledger/raw/phase/2/2/{trial}/3")
        ]));
        let both = scores(&row[3])?;
        for (mode, m) in [json!([72, 112]), json!(113)].into_iter().zip(&both) {
            for i in 0..2 {
                pages.push(json!([
                    KEY,
                    part,
                    mode,
                    m["metrics"][i],
                    m["baseline"][i],
                    m["candidate"][i],
                    m["ratio_milli"][i]
                ]));
            }
            pages.push(json!([
                KEY,
                part,
                mode,
                m["eligible"],
                m["reasons"],
                m["speed_1000x"],
                m["memory_1000x"]
            ]));
        }
        results.push(both);
    }
    let mut selection = receipt::select("add_phase_snapshot", [72, 113], &results[0], &results[1])?;
    let selected = [72, 113].iter().position(|m| selection["selected"] == *m);
    for metric in ["speed_1000x", "memory_1000x"] {
        selection[metric] =
            json!(selected.is_some_and(|i| results.iter().all(|r| r[i][metric] == true)));
    }
    if selection["selected"] == 72 {
        selection["selected"] = json!([72, 112]);
    }
    selection["modes"] = json!([[72, 112], 113]);
    selection["retry"] = json!(false);
    selection["promote"] = json!(false);
    selection["authority"] = json!([]);
    pages.insert(0, json!([KEY, "route", selection]));
    Ok(pages)
}

pub(in crate::native) fn probe() -> Result<Value> {
    super::super::rules::prove()?;
    let raw = collect(&path("WTN")?, &path("ZYME_BRIDGE")?, &path("ZYME_METER")?)?;
    Ok(json!({"pages":replay(&raw)?,"raw":raw,"authority":[],"dispatch":false,"promote":false}))
}
