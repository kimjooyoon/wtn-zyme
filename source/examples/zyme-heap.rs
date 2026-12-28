#[path = "../../perf/src/meter.rs"]
mod meter;
#[path = "zyme-heap/phase.rs"]
mod phase;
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

fn main() -> Result<()> {
    let layout =
        std::env::args_os().len() == 2 && std::env::args_os().nth(1).is_some_and(|k| k == "115");
    if cfg!(debug_assertions) || (!layout && std::env::args_os().len() != 1) {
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
