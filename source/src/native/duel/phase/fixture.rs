use super::*;
use std::{fmt::Write, time::Instant};
use wtn_zyme::book::phase::{Plan, seal};

pub(super) struct Prepared {
    pub task: Task,
    pub frame: Vec<u8>,
    pub tag: String,
    pub id: Value,
    pub ns: u64,
    pub request_bytes: usize,
    pub spans: Value,
    pub last: u16,
}

fn ledger(last: u16) -> Result<String> {
    let mut text = String::from("deposit a0 50000\n");
    for i in 0..last {
        writeln!(text, "offer c{i} a0 32")?;
        if i % 3 == 0 {
            writeln!(text, "cancel c{i} a0")?;
        }
    }
    Ok(text)
}

impl Prepared {
    pub fn new(mask: u8, trial: usize) -> Result<Self> {
        let (last, spans) = match trial {
            0 => (337, vec![[0, 1, 4096, 1]]),
            1 => (731, vec![[1023, -1, 1024, 32]]),
            2 => (
                43,
                vec![
                    [65535, -32767, 3, 2],
                    [0, 1, 43, 1],
                    [0, 0, 1, 19],
                    [1, 2, 43, 3],
                ],
            ),
            3 => (1, vec![[0, 0, 1, 32768]]),
            4 => (0, vec![[65535, 0, 1, 32768]]),
            5 => (2, vec![[0, 0, 1, 11], [1, 0, 1, 13]]),
            6 => (2, vec![[0, 0, 1, 11], [1, 0, 1, 14]]),
            7 => (1024, vec![[0, 1, 1024, 4]]),
            8 => (2, vec![[0, 0, 1, 1]; 512]),
            9 => (2, vec![[0, 0, 1, 17]]),
            10 => (2, vec![[0, 0, 1, 18]]),
            11 => (3, vec![[0, 0, 1, 21000], [1, 0, 1, 7600], [0, 0, 1, 4168]]),
            _ => return Err("phase_trial".into()),
        };
        let batch = ledger(last)?;
        let pin = hash(batch.as_bytes());
        let q = json!([64, 112, pin, mask, spans, 65536]);
        let mut agent = wtn_zyme::Agent::open(None).map_err(|_| "phase_agent")?;
        let start = Instant::now();
        let out = agent.request(&q).map_err(|_| "phase_compile")?;
        let ns = start.elapsed().as_nanos().try_into()?;
        let frame = hex::decode(out[5].as_str().ok_or("phase_hex")?)?;
        let digest = seal(&frame);
        let tag = hex::encode(digest);
        let plan = Plan::open(&frame, &digest).map_err(|_| "phase_open")?;
        let mut args = String::new();
        let mut positions = 0;
        let mut visits = 0;
        {
            let mut ids = plan.segments();
            for [first, step, n, w] in spans {
                for j in 0..n {
                    let id = u16::try_from(first + step * j)?;
                    check(ids.next() == Some((id, w as usize)), "phase_stride")?;
                    for _ in 0..w {
                        write!(args, " c{id}")?;
                    }
                    positions += w;
                    visits += 1;
                }
            }
            check(ids.next().is_none(), "phase_tail")?;
        }
        let mut reads = String::new();
        for (i, name) in ["phase_counts", "phases", "phase_runs"].iter().enumerate() {
            if mask & (1 << i) != 0 {
                writeln!(reads, "{name}{args}")?;
            }
        }
        check(
            out.as_array().is_some_and(|v| v.len() == 7)
                && out[0] == 64
                && out[1] == 112
                && out[2] == json!([mask, positions, visits, plan.bounds()])
                && out[3] == frame.len()
                && out[4] == tag
                && out[6] == false
                && hex::encode(plan.revision()) == pin,
            "phase_binding",
        )?;
        let answers = plan
            .render(0, |i| {
                if i >= last {
                    None
                } else if i % 3 == 0 {
                    Some("cancelled")
                } else {
                    Some("offered")
                }
            })
            .map_err(|_| "phase_render")?;
        let ack = format!("{{\"added\":{}}}\n", batch.lines().count()).into_bytes();
        let task = Task {
            batch: batch.into_bytes(),
            reads: reads.into_bytes(),
            answers,
            ack,
        };
        let request = serde_json::to_vec(&q)?;
        let id = json!([
            out[2],
            hash(&request),
            hash(&frame),
            tag,
            receipt::identity(&task, 1),
            hash(&task.ack)
        ]);
        Ok(Self {
            task,
            frame,
            tag,
            id,
            ns,
            request_bytes: request.len(),
            spans: q[4].clone(),
            last,
        })
    }

    pub fn run(&self, bridge: &Path, meter: &Path) -> Result<[u64; 2]> {
        let root = launch::fresh(&self.task.batch)?;
        self.run_at(bridge, meter, &root.0)
    }
    pub fn run_at(&self, bridge: &Path, meter: &Path, dir: &Path) -> Result<[u64; 2]> {
        self.mode(bridge, meter, dir, "112")
    }
    pub fn indexed(&self, bridge: &Path, meter: &Path) -> Result<[u64; 2]> {
        let root = launch::fresh(&self.task.batch)?;
        self.mode(bridge, meter, &root.0, "125")
    }
    fn mode(&self, bridge: &Path, meter: &Path, dir: &Path, mode: &str) -> Result<[u64; 2]> {
        let mut cmd = Command::new(meter);
        cmd.arg(bridge)
            .arg(mode)
            .arg(dir)
            .arg(&self.tag)
            .args(["0", "65535"]);
        let out = launch::isolated(cmd, dir, &self.frame, self.task.answers.len())?;
        launch::image(dir, &self.task.batch)?;
        check(out.stdout == self.task.answers, "phase_reply")?;
        Ok(out.costs)
    }

    pub fn deny(
        &self,
        bridge: &Path,
        wrong_pin: bool,
        corrupt: bool,
        grant: &[&str],
        error: u8,
    ) -> Result<()> {
        let before = if wrong_pin {
            b"".as_slice()
        } else {
            &self.task.batch
        };
        let root = launch::fresh(before)?;
        let mut input = self.frame.clone();
        if corrupt {
            input[3] ^= 1;
        }
        for mode in ["112", "125"] {
            let mut cmd = Command::new(bridge);
            cmd.arg(mode).arg(&root.0).arg(&self.tag).args(grant);
            let output = launch::capture(cmd, &root.0, &input, 128)?;
            launch::image(&root.0, before)?;
            check(
                output.status.code() == Some(1)
                    && output.stdout.is_empty()
                    && output
                        .stderr
                        .starts_with(format!("[-1,{error},").as_bytes())
                    && output.stderr.ends_with(b"]\n"),
                "phase_refusal",
            )?;
        }
        Ok(())
    }
}
