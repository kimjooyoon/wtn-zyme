use crate::{Result, Value, hash, meter, pipe, record};
use serde_json::json;
use std::{io, path::Path};

#[path = "answer.rs"]
mod answer;
#[cfg(test)]
#[path = "cases.rs"]
mod cases;
#[path = "close/worker.rs"]
mod close;
#[path = "decide.rs"]
mod decide;
#[path = "framing.rs"]
mod framing;
#[path = "market.rs"]
mod market;
#[path = "scope.rs"]
mod scope;
#[path = "flights/worker.rs"]
mod worker;

fn exchange(mut cmd: std::process::Command, packet: &[u8]) -> Result<Vec<u8>> {
    cmd.env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("LC_ALL", "C")
        .env("HOME", ".")
        .env("TMPDIR", ".")
        .env("LINES_KEYS", "keys")
        .env("LINES_CACHE", "cache");
    pipe::exchange(&mut cmd, packet, 8 << 20, "review_host")
}

fn peak() -> Result<u64> {
    let mut usage = std::mem::MaybeUninit::<libc::rusage>::uninit();
    if unsafe { libc::getrusage(libc::RUSAGE_CHILDREN, usage.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error().into());
    }
    u64::try_from(unsafe { usage.assume_init() }.ru_maxrss)?
        .checked_mul(meter::UNIT)
        .filter(|&n| n > 0)
        .ok_or("review_child_rss".into())
}

pub(super) fn run(bin: &Path, candidate: bool) -> Result<()> {
    let input = pipe::receive(io::stdin().lock(), 1 << 20)?;
    let payload = record::record(&input)?;
    if payload[0] == 72 {
        return worker::run(bin, candidate, &payload);
    }
    if payload[0] == 73 {
        return close::run(bin, candidate, &payload);
    }
    let rows = payload
        .as_array()
        .filter(|r| (1..=512).contains(&r.len()))
        .ok_or("review_cases")?;
    let mut tickets = vec![Value::Null; rows.len()];
    let mut queries = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        scope::verify(row)?;
        if candidate {
            let Some(ticket) = decide::ticket(row)? else {
                continue;
            };
            tickets[i] = ticket;
        }
        queries.push((i, &row[2]));
    }
    let packet = framing::frames(&queries)?;
    let out = exchange(market::open(&std::env::current_dir()?, bin)?, &packet)?;
    let child = peak()?;
    let answers = answer::outcomes(&out, &queries)?;
    if answers.len() != queries.len() {
        return Err("review_count".into());
    }
    for ((i, _), ok) in queries.iter().zip(answers) {
        if candidate && !ok {
            return Err("review_drift".into());
        }
        if !candidate && ok {
            tickets[*i] = decide::baseline(&rows[*i])?;
        }
    }
    println!(
        "{}",
        json!([tickets, queries.len(), packet.len(), hash(&packet), child])
    );
    Ok(())
}
