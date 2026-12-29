use super::*;
use crate::native::duel::phase::source;
use std::time::Instant;
use wtn_zyme::{
    Agent,
    book::fused::snapshot::{self, Commit},
};

fn inputs(part: usize) -> Result<Task> {
    if part < 2 {
        return source::mixed(part);
    }
    let mut task = source::mixed(0)?;
    let ids = " c7 c6 c5 c4 c3 c2 c1 c0";
    task.reads = QUERIES
        .map(|name| format!("{name}{ids}\n"))
        .join("")
        .into_bytes();
    let scan = Agent::open(None)
        .map_err(|_| "agent")?
        .request(&json!([
            64,
            112,
            hash(&task.batch),
            7,
            [[7, -1, 8, 1]],
            1024
        ]))
        .map_err(|_| "snapshot_dense")?;
    let raw = hex::decode(scan[5].as_str().ok_or("scan")?)?;
    task.answers =
        wtn_zyme::book::phase::Plan::open(&raw, &corpus::digest(scan[4].as_str().ok_or("seal")?)?)
            .and_then(|p| {
                p.render(1, |k| match k {
                    0 => Some("cancelled"),
                    1 => Some("offered"),
                    _ => None,
                })
            })
            .map_err(|_| "snapshot_answer")?;
    Ok(task)
}
pub(super) fn build(part: usize) -> Result<Episode> {
    case(part).map(|(episode, _)| episode)
}
pub(super) fn case(part: usize) -> Result<(Episode, stage::Input)> {
    let mut task = inputs(part)?;
    let mut agent = Agent::open(None).map_err(|_| "snapshot_agent")?;
    let src = lifecycle::source(
        &[json!([5, "c0", "a0"]), json!([17])],
        &[],
        &serde_json::from_slice(lifecycle::SCHEMA)?,
    )?;
    let (key, statements) = lifecycle::prepare(&mut agent, &src)?;
    check(statements == b"cancel c0 a0\nday\n", "snapshot_events")?;
    let seed = task
        .batch
        .strip_suffix(statements.as_slice())
        .ok_or("snapshot_seed")?
        .to_vec();
    let pin = hash(&seed);
    let digest = hash(&statements);
    let text = std::str::from_utf8(&task.reads)?;
    let request = json!([64, 142, pin, key, src, [], text, 0]);
    let prep = json!([64, 143, pin, key, src, [], text, seed.len(), digest, 0]);
    let start = Instant::now();
    let reply = agent.request(&prep).map_err(|_| "snapshot_prepare")?;
    let msr = u64::try_from(start.elapsed().as_nanos())?;
    let info = &reply[2];
    let seal = info[1][3].as_str().ok_or("seal")?;
    let ticket = reply[3][2].clone();
    let mut read = reply[3][3].clone();
    let grant = read[2].as_str().ok_or("key")?.to_owned();
    let code = if part < 2 { 141 } else { 112 };
    let release = |op: &str, mut q: Value, key: &str, cap: &Value| -> Result<Vec<u8>> {
        q[6] = Value::Null;
        let mut buf = serde_json::to_vec(&q)?;
        buf.push(10);
        buf.extend(&task.reads);
        let mut out = Vec::new();
        snapshot::native(op, &[key.to_owned(), cap.to_string()], &buf[..], &mut out)
            .map_err(|_| "snapshot_native")?;
        Ok(out)
    };
    let frame = release("142", request.clone(), seal, &info[2][4])?;
    let history = release("143", prep.clone(), &grant, &read[3][4])?;
    let input = stage::Input::new(prep, &task.reads, &reply, &history, &frame)?;
    let parse = corpus::digest;
    let opened = Commit::open_snapshot(&frame, &parse(&pin)?, &parse(seal)?, &parse(&digest)?)
        .map_err(|_| "snapshot_open")?;
    let reads = opened.reads.reads();
    let visits = opened.reads.visits();
    let [lo, hi] = opened.reads.bounds();
    let bound = opened.reads.view_bound();
    let writes = opened.count;
    let verbs = opened.verbs;
    let width = [1101, 32768, 8][part];
    let key = hash(&history);
    check(
        frame[4] == code
            && writes == 2
            && verbs == 131104
            && opened.required_reads() == 7
            && opened.statements.as_bytes() == statements
            && reads == 3 * width
            && visits == width
            && bound == 1152 + 2 * width
            && info[3].is_null()
            && reply[4] == false
            && read[4].is_null()
            && read[1] == 120
            && read[2] == ticket[2]
            && reply[3][4] == reads
            && ticket[4] == false
            && reply[3][5] == false
            && *info
                == json!([
                    64,
                    [142, 3, pin, seal],
                    [
                        writes,
                        verbs,
                        reads,
                        visits,
                        frame.len(),
                        [code, 7, lo, hi, bound]
                    ],
                    null,
                    false
                ]),
        "snapshot_bind",
    )?;
    read[4] = json!(hex::encode(&history));
    check(
        read == agent
            .request(&json!([64, 120, ticket, [142, text], 2 * history.len()]))
            .map_err(|_| "snapshot_replay")?
            && info == &agent.request(&request).map_err(|_| "snapshot_header")?,
        "snapshot_ticket",
    )?;
    let words = vec![
        pin,
        seal.to_owned(),
        digest,
        verbs.to_string(),
        writes.to_string(),
        statements.len().to_string(),
        "7".into(),
        lo.to_string(),
        hi.to_string(),
        reads.to_string(),
        bound.to_string(),
    ];
    task.ack = b"{\"added\":2}\n".to_vec();
    let id = hash(&serde_json::to_vec(&(
        part,
        &words,
        hash(&task.batch),
        hash(&task.reads),
        hash(&task.ack),
        hash(&task.answers),
        hash(&frame),
        hash(&serde_json::to_vec(&reply)?),
        key,
    ))?);
    let unit = corpus::Unit {
        ticket,
        read,
        frame,
        words,
        msr,
        statements,
        queries: task.reads.clone(),
        writes,
        verbs,
        shape: [reads, visits],
    };
    Ok((
        Episode {
            seed,
            unit,
            task,
            id,
        },
        input,
    ))
}

pub(super) fn recover(e: &Episode, zy: &Path) -> Result<()> {
    let view = &e.unit.read;
    let wire = hex::decode(view[4].as_str().ok_or("snapshot_read")?)?;
    let after = &e.task.batch;
    let suffix = [&after[..], b"cancel c1 a0\nday\n"].concat();
    for (state, allowed) in [(&e.seed, false), (after, true), (&suffix, true)] {
        let dir = launch::fresh(state)?;
        let mut cmd = Command::new(zy);
        let limit = e.task.answers.len();
        cmd.arg("120")
            .arg(&dir.0)
            .arg(view[2].as_str().ok_or("grant")?)
            .arg(hash(state))
            .arg(state.len().to_string())
            .arg(limit.to_string())
            .args(&e.unit.words[6..10]);
        let reply = launch::capture(cmd, &dir.0, &wire, limit)?;
        launch::image(&dir.0, state)?;
        check(
            if allowed {
                reply.status.success() && reply.stderr.is_empty() && reply.stdout == e.task.answers
            } else {
                !reply.status.success() && reply.stdout.is_empty()
            },
            "snapshot_recover",
        )?;
    }
    Ok(())
}
