#[path = "zyme-heap/cursor.rs"]
mod cursor;
#[path = "zyme-heap/lowering.rs"]
mod lowering;
#[path = "../../perf/src/meter.rs"]
mod meter;
#[path = "zyme-heap/patch.rs"]
mod patch;
#[path = "zyme-heap/phase.rs"]
mod phase;
#[path = "zyme-heap/stage.rs"]
mod stage;
#[path = "zyme-heap/wire.rs"]
mod wire;
use sha2::{Digest, Sha256};
use std::io::{self, Read};
use wtn_zyme::Agent;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn run(row: &[u8]) -> Result<Vec<u8>> {
    Agent::stream_bundle(row)
        .or_else(|| Agent::stream_columns(row))
        .ok_or_else(|| "frame".into())
}

fn control() -> Result<()> {
    let base = meter::reset();
    let mut sample = Vec::<u8>::with_capacity(64);
    sample.resize(64, 1);
    sample.reserve_exact(65536 - 64);
    std::hint::black_box(&sample);
    let peak = meter::peak(base);
    drop(sample);
    if peak != 65536 || meter::reset() != base {
        return Err("heap_control".into());
    }
    Ok(())
}

fn point(row: &[u8], want: &[u8]) -> Result<[usize; 4]> {
    let base = meter::reset();
    let answer = run(std::hint::black_box(row))?;
    let peak = meter::peak(base);
    let held = meter::reset().checked_sub(base).ok_or("heap_debt")?;
    if answer != want || peak < held || held != answer.capacity() {
        return Err("heap_output".into());
    }
    drop(answer);
    if meter::reset() != base {
        return Err("heap_leak".into());
    }
    Ok([row.len(), want.len(), peak, held])
}

fn group(bytes: &[u8], mode: Option<bool>) -> Result<()> {
    let rows: Vec<_> = bytes
        .strip_suffix(b"\n")
        .ok_or("group_lf")?
        .split(|c| *c == 10)
        .collect();
    if !(1..=16).contains(&rows.len()) {
        return Err("group_count".into());
    }
    let sample = || -> Result<_> {
        let base = meter::reset();
        let mut out = Vec::with_capacity(rows.len());
        for row in &rows {
            let row = std::hint::black_box(row);
            out.push(match mode {
                None => run(row)?,
                Some(window) => Agent::stream_preview_group(row, window).ok_or("group_route")?,
            });
        }
        let peak = meter::peak(base);
        let held = meter::reset().checked_sub(base).ok_or("group_debt")?;
        if held
            != out.capacity() * std::mem::size_of::<Vec<u8>>()
                + out.iter().map(Vec::capacity).sum::<usize>()
            || peak < held
        {
            return Err("group_held".into());
        }
        let mut digest = Sha256::new();
        for reply in out {
            digest.update(&reply);
            digest.update([10]);
        }
        if meter::reset() != base {
            return Err("group_leak".into());
        }
        Ok((hex::encode(digest.finalize()), peak, held))
    };
    let result = sample()?;
    if result != sample()? {
        return Err("group_repeat".into());
    }
    serde_json::to_writer(
        io::stdout().lock(),
        &(hex::encode(Sha256::digest(bytes)), result),
    )?;
    Ok(())
}

fn main() -> Result<()> {
    let stage = std::env::args_os().nth(1).is_some_and(|k| k == "144");
    let layout =
        std::env::args_os().len() == 2 && std::env::args_os().nth(1).is_some_and(|k| k == "115");
    let compile = std::env::args_os().nth(1).is_some_and(|k| k == "112");
    let cursor = std::env::args_os().nth(1).is_some_and(|k| k == "130");
    let refresh = std::env::args_os().nth(1).is_some_and(|k| k == "139");
    let patch = std::env::args_os().nth(1).is_some_and(|k| k == "134");
    let minimize = std::env::args_os().nth(1).is_some_and(|k| k == "133");
    let lower = std::env::args_os().nth(1).is_some_and(|k| k == "132");
    let grouped = match std::env::args_os()
        .nth(1)
        .as_deref()
        .and_then(|s| s.to_str())
    {
        Some("118") => Some(None),
        Some("window") => Some(Some(true)),
        Some("retained") => Some(Some(false)),
        _ => None,
    };
    if cfg!(debug_assertions)
        || (std::env::args_os().len() != 1
            && (std::env::args_os().len() != 2
                || !stage
                    && !layout
                    && !compile
                    && !cursor
                    && !lower
                    && !minimize
                    && !patch
                    && !refresh
                    && grouped.is_none()))
    {
        return Err("heap_mode".into());
    }
    let mut bytes = vec![];
    io::stdin()
        .lock()
        .take((8 << 20) + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > 8 << 20 {
        return Err("heap_input".into());
    }
    control()?;
    if stage {
        return stage::compare(&bytes);
    }
    if patch || refresh {
        return patch::compare(&bytes, refresh);
    }
    if lower || minimize {
        return lowering::compare(&bytes, minimize);
    }
    if cursor {
        return cursor::compare(&bytes);
    }
    if compile {
        return wire::measure(&bytes);
    }
    if let Some(mode) = grouped {
        return group(&bytes, mode);
    }
    if layout {
        return phase::compare(&bytes);
    }
    let mut readings = vec![];
    let mut hash = Sha256::new();
    for row in bytes
        .strip_suffix(b"\n")
        .ok_or("heap_lf")?
        .split(|c| *c == 10)
    {
        if readings.len() >= 512 {
            return Err("heap_pages".into());
        }
        let want = run(row)?;
        hash.update(&want);
        hash.update(b"\n");
        let a = point(row, &want)?;
        if point(row, &want)? != a {
            return Err("heap_repeat".into());
        }
        readings.push(a);
    }
    let result = (
        hex::encode(Sha256::digest(&bytes)),
        hex::encode(hash.finalize()),
        readings,
    );
    serde_json::to_writer(io::stdout().lock(), &result)?;
    Ok(())
}
