use super::*;
use crate::native::duel::phase::matrix::{cases::transition, original, wire};
use std::time::Instant;
use wtn_zyme::{Agent, book::fused::matrix::Commit};

pub(super) struct Trial {
    before: Vec<u8>,
    delta: Vec<u8>,
    after: Vec<u8>,
    rpc: Vec<u8>,
    answer: Vec<u8>,
    frame: Vec<u8>,
    words: Vec<String>,
    read: Value,
    pub id: Value,
    pub ns: u64,
}
const ACK: &[u8] = b"{\"added\":2}\n";

pub(super) fn build(i: usize) -> Result<Trial> {
    let case = transition(i)?;
    let pin = hash(&case.before);
    let digest = hash(&case.delta);
    let after = [&case.before[..], &case.delta].concat();
    let rpc = wire::request(&case.args);
    let mut agent = Agent::open(None).map_err(|_| "event_matrix_agent")?;
    let (key, lowered) = lifecycle::prepare(&mut agent, &case.source)?;
    check(
        lowered == case.delta && case.args["revision"] == hash(&after),
        "event_matrix_lower",
    )?;
    let mut args = case.args.clone();
    args.as_object_mut()
        .ok_or("event_matrix_args")?
        .remove("revision");
    let previous = agent
        .request(&json!([64, 135, pin, args, 1048576, 4096]))
        .map_err(|_| "event_matrix_previous")?;
    let q = json!([64, 136, pin, key, case.source, [], previous, 0]);
    let prepare = json!([
        64,
        137,
        pin,
        key,
        case.source,
        [],
        previous,
        case.before.len(),
        digest,
        4096
    ]);
    let start = Instant::now();
    let ready = agent
        .request(&prepare)
        .map_err(|_| "event_matrix_prepare")?;
    let ns = u64::try_from(start.elapsed().as_nanos())?;
    let quote = &ready[2];
    let restart = &ready[3];
    let read = restart[3].clone();
    let seal = quote[1][3].as_str().ok_or("event_matrix_seal")?.to_owned();
    let parse = corpus::digest;
    let tag = parse(&seal)?;
    let frame = agent
        .prepare_commit(&q)
        .and_then(|p| p.release(&tag, 1 << 21))
        .map_err(|_| "event_matrix_release")?;
    let batch = Commit::open_matrix(&frame, &parse(&pin)?, &tag, &parse(&digest)?)
        .map_err(|_| "event_matrix_open")?;
    let [lo, hi] = batch.reads.bounds();
    let count = batch.reads.row_count();
    let positions = batch.reads.positions();
    let bytes = batch.reads.limit();
    let prices = batch.reads.prices();
    check(
        ready[4] == false
            && read[1] == 120
            && read[5] == false
            && restart[4] == positions
            && restart[5] == false
            && batch.count == 2
            && batch.verbs == 48
            && batch.statements.as_bytes() == case.delta
            && batch.required_reads() == 1
            && *quote
                == json!([
                    64,
                    [136, 3, pin, seal],
                    [
                        2,
                        48,
                        positions,
                        prices[0],
                        frame.len(),
                        [136, count, lo, hi, 384 * count]
                    ],
                    null,
                    false
                ])
            && *restart
                == agent
                    .request(&json!([64, 129, case.before.len(), digest, q, 4096]))
                    .map_err(|_| "event_matrix_ticket")?,
        "event_matrix_binding",
    )?;
    let words = vec![
        pin.clone(),
        seal.clone(),
        digest.clone(),
        "48".into(),
        "2".into(),
        case.delta.len().to_string(),
        "1".into(),
        lo.to_string(),
        hi.to_string(),
        positions.to_string(),
        bytes.to_string(),
    ];
    for select in [case.compact.clone(), args] {
        let mut alt = prepare.clone();
        alt[6] = select;
        check(
            agent
                .request(&alt)
                .map_err(|_| "event_matrix_alternative")?
                == ready,
            "event_matrix_alias",
        )?;
    }
    let id = json!([
        [
            case.before.len(),
            case.delta.len(),
            rpc.len(),
            frame.len(),
            case.expected.len(),
            read[3][4]
        ],
        [lo, hi],
        count,
        prices,
        pin,
        digest,
        hash(&after),
        hash(&rpc),
        hash(&case.expected),
        seal,
        read[2],
        hash(&frame),
        hash(&serde_json::to_vec(&read)?)
    ]);
    Ok(Trial {
        before: case.before,
        delta: case.delta,
        after,
        rpc,
        answer: case.expected,
        frame,
        words,
        read,
        id,
        ns,
    })
}

impl Trial {
    fn baseline(&self, wt: &Path, meter: &Path) -> Result<[[u64; 2]; 2]> {
        let d = launch::fresh(&self.before)?;
        let mut cmd = Command::new(meter);
        cmd.arg(wt).arg(&d.0).args(["add", "-"]);
        let append = launch::isolated(cmd, &d.0, &self.delta, ACK.len())?;
        launch::image(&d.0, &self.after)?;
        check(append.stdout == ACK, "event_matrix_receipt")?;
        let mut cmd = Command::new(meter);
        cmd.arg(wt).arg(&d.0).arg("mcp");
        let lookup = launch::isolated(cmd, &d.0, &self.rpc, 1 << 20)?;
        original(&lookup.stdout, &self.answer)?;
        launch::image(&d.0, &self.after)?;
        Ok([append.costs, lookup.costs])
    }
    fn fused(&self, zy: &Path, meter: &Path) -> Result<[u64; 2]> {
        let d = launch::fresh(&self.before)?;
        let mut cmd = Command::new(meter);
        cmd.arg(zy).arg("136").arg(&d.0).args(&self.words);
        let reply = launch::isolated(cmd, &d.0, &self.frame, ACK.len() + self.answer.len() + 1)?;
        launch::image(&d.0, &self.after)?;
        check(
            reply
                .stdout
                .strip_prefix(ACK)
                .and_then(|s| s.strip_suffix(b"\n"))
                == Some(&self.answer[..]),
            "event_matrix_post",
        )?;
        Ok(reply.costs)
    }
    fn restore(&self, zy: &Path) -> Result<()> {
        let bytes = hex::decode(self.read[4].as_str().ok_or("event_matrix_read")?)?;
        for (log, ok) in [
            (&self.before[..], false),
            (&self.after, true),
            (&[&self.after[..], b"day\n"].concat(), true),
        ] {
            let root = launch::fresh(log)?;
            let mut cmd = Command::new(zy);
            cmd.arg("120")
                .arg(&root.0)
                .arg(self.read[2].as_str().ok_or("event_matrix_key")?)
                .arg(hash(log))
                .arg(log.len().to_string())
                .arg((self.answer.len() + 1).to_string())
                .args(&self.words[6..10]);
            let replay = launch::capture(cmd, &root.0, &bytes, self.answer.len() + 1)?;
            launch::image(&root.0, log)?;
            check(
                if ok {
                    replay.status.success()
                        && replay.stderr.is_empty()
                        && replay.stdout.strip_suffix(b"\n") == Some(&self.answer[..])
                } else {
                    !replay.status.success() && replay.stdout.is_empty()
                },
                "event_matrix_recovery",
            )?;
        }
        Ok(())
    }
    pub(super) fn measure(
        &self,
        wt: &Path,
        zy: &Path,
        meter: &Path,
        paired: bool,
    ) -> Result<Vec<Sample>> {
        self.restore(zy)?;
        if !paired {
            self.baseline(wt, meter)?;
            self.fused(zy, meter)?;
            return Ok(vec![]);
        }
        let mut data = Vec::with_capacity(PAIRS);
        for j in 0..PAIRS + WARM {
            let order = (j + WARM) % 2;
            let ([a, b], c) = if order == 0 {
                (self.baseline(wt, meter)?, self.fused(zy, meter)?)
            } else {
                let f = self.fused(zy, meter)?;
                (self.baseline(wt, meter)?, f)
            };
            if j >= WARM {
                data.push((j - WARM, order, [a, b, c]))
            }
        }
        Ok(data)
    }
}
