use super::{Result, Value, check, hash, json, run::Case};
use crate::native::duel::{SCOPE, launch, race};
use std::{path::Path, process::Command};

fn refused(c: Command, root: &Path, packet: &[u8], state: &[u8], code: u8, i: usize) -> Result<()> {
    let result = launch::capture(c, root, packet, 512)?;
    launch::image(root, state)?;
    let error = format!("[-1,{code},{i}]\n");
    if result.status.code() != Some(1)
        || !result.stdout.is_empty()
        || result.stderr != error.as_bytes()
    {
        return Err(format!("fused_reject/{code}/{i}").into());
    }
    Ok(())
}

pub(super) fn gates(case: &Case, zy: &Path) -> Result<()> {
    let dir = launch::fresh(&case.seed)?;
    let root = &dir.0;
    let cmd = |scope| case.command(zy, root, 1, &scope);
    let packet = &case.input[1];
    let mut corrupt = packet.clone();
    *corrupt.last_mut().ok_or("fused_empty")? ^= 1;
    refused(cmd(SCOPE), root, &corrupt, &case.seed, 31, 0)?;
    refused(
        cmd(SCOPE),
        root,
        &packet[..packet.len() - 1],
        &case.seed,
        25,
        0,
    )?;
    let mut over = packet.clone();
    over.push(0);
    refused(cmd(SCOPE), root, &over, &case.seed, 25, 0)?;
    let mut grant = SCOPE;
    grant[0] &= !1;
    refused(cmd(grant), root, packet, &case.seed, 18, 0)?;
    grant = SCOPE;
    let end = case.identity[6].as_u64().ok_or("fused_count")? - 1;
    grant[9] = end;
    refused(cmd(grant), root, packet, &case.seed, 18, end as usize)?;
    let out = launch::capture(
        cmd(SCOPE),
        root,
        packet,
        case.task.answers.len() + case.task.ack.len(),
    )?;
    check(
        out.status.success() && out.stderr.is_empty() && case.expected(&out.stdout),
        "fused_commit",
    )?;
    launch::image(root, &case.task.batch)?;
    refused(cmd(SCOPE), root, packet, &case.task.batch, 19, 0)
}

fn conflict(zy: &Path) -> Result<usize> {
    let dir = launch::fresh(b"")?;
    let root = &dir.0;
    let pin = hash(b"");
    race::contend(root, |input| {
        let row = wtn_zyme::book::post::input::decode(
            std::str::from_utf8(input)?
                .strip_suffix('\n')
                .ok_or("fused_terminator")?,
        )
        .ok_or("fused_deposit")?;
        let who = row[1];
        let q = json!([64, 104, pin, [row], [[who], [who]], 512]);
        let v = wtn_zyme::Agent::open(None)
            .and_then(|mut a| a.request(&q))
            .map_err(|_| "fused_deposit")?;
        let bytes = hex::decode(v[3].as_str().ok_or("fused_wire")?)?;
        let mut cmd = Command::new(zy);
        cmd.arg("104")
            .arg(root)
            .arg(&pin)
            .arg(v[1][3].as_str().ok_or("fused_tag")?)
            .args(SCOPE.map(|v| v.to_string()));
        let mut r = launch::capture(cmd, root, &bytes, 1024)?;
        if r.status.success() {
            let ack = b"{\"added\":1}\n";
            let body = format!(
                "{{\"can_withdraw\":null,\"has\":{},\"held\":[],\"today\":0,\"who\":\"a{who}\"}}\n",
                row[3]
            );
            check(
                r.stdout.strip_prefix(&ack[..]) == Some(body.repeat(2).as_bytes()),
                "fused_winner",
            )?;
            r.stdout.truncate(ack.len());
        }
        Ok((r.status.success(), r.stdout, r.stderr))
    })
}

pub(super) fn atomic(bins: Option<(&Path, &Path)>) -> Result<Value> {
    let seed = b"deposit a1 13\n";
    let mut ids = Vec::new();
    let mut agent = wtn_zyme::Agent::open(None).map_err(|_| "fused_agent")?;
    for pos in 0..5 {
        let mut rows = vec![[2, 1, 0, 1]; 5];
        rows[pos] = [4, 1, 0, 50];
        let pin = hash(seed);
        let q = json!([64, 104, pin, rows, [[1], [1, 9], [1]], 4096]);
        let v = agent.request(&q).map_err(|_| "fused_rejected_input")?;
        let tag = v[1][3].as_str().ok_or("fused_tag")?;
        let packet = hex::decode(v[3].as_str().ok_or("fused_packet")?)?;
        let mut lines = ["deposit a1 1\n"; 5];
        lines[pos] = "withdraw a1 50\n";
        let body = lines.concat();
        if let Some((wt, zy)) = bins {
            let dir = launch::fresh(seed)?;
            let out = launch::run(wt, 0, &dir.0, body.as_bytes(), 4096)?;
            launch::image(&dir.0, seed)?;
            check(
                !out.status.success()
                    && [&out.stdout, &out.stderr]
                        .into_iter()
                        .any(|v| v.windows(7).any(|b| b == b"refused")),
                "fused_refused_wtn",
            )?;
            let dir = launch::fresh(seed)?;
            let mut cmd = Command::new(zy);
            cmd.arg("104")
                .arg(&dir.0)
                .arg(pin)
                .arg(tag)
                .args(SCOPE.map(|v| v.to_string()));
            refused(cmd, &dir.0, &packet, seed, 7, pos)?;
        }
        ids.push((pos, hash(body.as_bytes()), tag.to_owned()));
    }
    let winners = match bins {
        Some((_, zy)) => conflict(zy)?,
        None => 1,
    };
    Ok(json!([
        hash(seed),
        hash(&serde_json::to_vec(&ids)?),
        ids.len(),
        [31, 25, 25, 18, 18, 19],
        [race::LANES, winners]
    ]))
}
