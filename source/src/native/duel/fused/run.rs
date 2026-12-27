use super::{Result, Sample, Value, check, hash, json};
use crate::native::duel::{
    PAIRS, SCOPE, SUBJECTS, Task, WARM, gather, launch, path, scale, scatter,
};
use std::{path::Path, process::Command, time::Instant};
use wtn_zyme::{
    Agent,
    book::{fused::Commit, post},
};

pub(super) struct Case {
    pub seed: Vec<u8>,
    pub task: Task,
    pub input: [Vec<u8>; 2],
    pub tags: [String; 2],
    pub identity: Value,
    pub prep: [u64; 3],
}

pub(super) fn cases() -> Result<[(Vec<u8>, Task); 4]> {
    let [first, last] = gather::tasks(1)?;
    check(
        last.batch.starts_with(&first.batch) && last.answers != first.answers,
        "fused_head",
    )?;
    Ok([
        (Vec::new(), Task::new(SUBJECTS[0])?),
        (Vec::new(), Task::new(SUBJECTS[1])?),
        (first.batch, last),
        (Vec::new(), Task::new(scale::SUBJECTS[1])?),
    ])
}

impl Case {
    pub(super) fn new(seed: Vec<u8>, mut task: Task) -> Result<Self> {
        let add = task
            .batch
            .strip_prefix(seed.as_slice())
            .ok_or("fused_seed")?;
        let rows = std::str::from_utf8(add)?
            .lines()
            .map(|line| post::input::decode(line).ok_or("fused_verb"))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let reads = std::str::from_utf8(&task.reads)?
            .lines()
            .map(scatter::query)
            .collect::<Result<Vec<_>>>()?;
        task.ack = format!("{{\"added\":{}}}\n", rows.len()).into_bytes();
        let pin = hash(&seed);
        let rev: [u8; 32] = hex::decode(&pin)?.try_into().map_err(|_| "fused_pin")?;
        let mut agent = Agent::open(None).map_err(|_| "fused_agent")?;
        let mut req = json!([64, 76, pin, rows, reads]);
        let start = Instant::now();
        let plain = agent.request(&req).map_err(|_| "fused_text")?;
        let ns = start.elapsed().as_nanos().try_into()?;
        let text = plain[3].as_str().ok_or("fused_string")?.as_bytes();
        let text_tag = hex::encode(post::seal(76, &rev, text));
        check(
            text.strip_prefix(add) == Some(task.reads.as_slice())
                && plain[1] == json!([76, 3, pin, text_tag]),
            "fused_lower",
        )?;
        req[1] = 104.into();
        req.as_array_mut()
            .ok_or("fused_q")?
            .push((2 * wtn_zyme::book::fused::MAX_BYTES).into());
        let start = Instant::now();
        let out = agent.request(&req).map_err(|_| "fused_compile")?;
        let hex_frame = hex::decode(out[3].as_str().ok_or("fused_hex")?)?;
        let ns2 = start.elapsed().as_nanos().try_into()?;
        let tag = post::seal(104, &rev, &hex_frame);
        req[5] = 0.into();
        let start = Instant::now();
        let prepared = agent.prepare_commit(&req).map_err(|_| "fused_prepare")?;
        let frame = prepared
            .release(&tag, hex_frame.len())
            .map_err(|_| "fused_release")?;
        let ns3 = start.elapsed().as_nanos().try_into()?;
        check(frame == hex_frame, "fused_direct")?;
        let code = Commit::open(&frame, &rev, &tag).map_err(|_| "fused_open")?;
        let keys = code.reads().keys().len();
        let debit = rows.iter().map(|r| r[3]).sum::<u64>();
        check(
            out[1] == json!([104, 3, pin, hex::encode(tag)])
                && out[2] == json!([rows.len(), debit, reads.len(), keys, frame.len()])
                && out[4] == false
                && code.writes().eq(rows.iter().copied().map(Ok))
                && code
                    .reads()
                    .queries()
                    .map(|(a, c)| match c {
                        None => json!([a]),
                        Some(k) => json!([a, k]),
                    })
                    .eq(reads.iter().cloned()),
            "fused_roundtrip",
        )?;
        let tags = [text_tag, hex::encode(tag)];
        let identity = json!([
            pin,
            hash(&task.batch),
            hash(add),
            hash(&task.reads),
            hash(&task.ack),
            hash(&task.answers),
            rows.len(),
            reads.len(),
            keys,
            [text.len(), frame.len()],
            tags
        ]);
        Ok(Self {
            seed,
            task,
            input: [text.to_vec(), frame],
            tags,
            identity,
            prep: [ns, ns2, ns3],
        })
    }

    pub(super) fn command(&self, bin: &Path, dir: &Path, arm: usize, scope: &[u64; 10]) -> Command {
        let mut c = Command::new(bin);
        c.arg(["76", "104"][arm])
            .arg(dir)
            .arg(hash(&self.seed))
            .arg(&self.tags[arm])
            .args(scope.map(|n| n.to_string()));
        c
    }

    pub(super) fn expected(&self, stdout: &[u8]) -> bool {
        stdout.strip_prefix(self.task.ack.as_slice()) == Some(self.task.answers.as_slice())
    }

    pub(super) fn bridge(&self, zy: &Path, arm: usize) -> Result<[u64; 2]> {
        let dir = launch::fresh(&self.seed)?;
        let child = self.command(zy, &dir.0, arm, &SCOPE);
        let mut cmd = Command::new(path("ZYME_METER")?);
        cmd.arg(zy).args(child.get_args());
        let out = launch::isolated(
            cmd,
            &dir.0,
            &self.input[arm],
            self.task.ack.len() + self.task.answers.len(),
        )
        .map_err(|err| format!("fused_bridge/{arm}/{err}"))?;
        launch::image(&dir.0, &self.task.batch)?;
        check(self.expected(&out.stdout), "fused_bytes")?;
        Ok(out.costs)
    }

    pub(super) fn original(&self, wt: &Path) -> Result<[[u64; 2]; 2]> {
        let dir = launch::fresh(&self.seed)?;
        let t = &self.task;
        let mut costs = [[0; 2]; 2];
        for (i, (input, output)) in [
            (&t.batch[self.seed.len()..], &t.ack),
            (t.reads.as_slice(), &t.answers),
        ]
        .into_iter()
        .enumerate()
        {
            let result = launch::measured(wt, i as u8, &dir.0, input, output.len())?;
            launch::image(&dir.0, &t.batch)?;
            check(result.stdout == *output, "fused_reference")?;
            costs[i] = result.costs;
        }
        Ok(costs)
    }

    pub(super) fn measure(&self, wt: &Path, zy: &Path) -> Result<Vec<Sample>> {
        let mut rows = Vec::with_capacity(PAIRS);
        for k in 0..WARM + PAIRS {
            let index =
                (k + scatter::ORDER.len() - WARM % scatter::ORDER.len()) % scatter::ORDER.len();
            let mut paid = [[0; 2]; 4];
            for arm in scatter::ORDER[index] {
                if arm == 0 {
                    let [write, read] = self.original(wt)?;
                    paid[0] = write;
                    paid[1] = read;
                } else {
                    paid[1 + arm] = self.bridge(zy, arm - 1)?;
                }
            }
            if k >= WARM {
                rows.push((k - WARM, index, paid));
            }
        }
        Ok(rows)
    }
}
