mod ledger;
use std::{
    io::{self, BufRead, Read, Write},
    process::ExitCode,
};
use wtn_zyme::{Fault, LIMIT, compile, frontier};
fn input(r: impl Read) -> Result<Vec<u8>, Fault> {
    let mut v = Vec::new();
    r.take(LIMIT as u64 + 1)
        .read_to_end(&mut v)
        .map_err(|_| (11, 0))?;
    Ok(v)
}
fn run() -> Result<(), Fault> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let mut stdin = io::stdin().lock();
    let mut out = io::BufWriter::new(io::stdout().lock());
    let ioerr = |_| (11, 0);
    match args.as_slice() {
        [mode, rest @ ..] if mode == "x" => return ledger::run(rest, input(stdin)?),
        [mode] if mode == "r" => {
            let mut session = wtn_zyme::Session::default();
            let mut line = Vec::new();
            loop {
                line.clear();
                let n = (&mut stdin)
                    .take(1 << 24)
                    .read_until(b'\n', &mut line)
                    .map_err(ioerr)?;
                if n == 0 {
                    break;
                }
                if n == 1 << 24 {
                    return Err((4, n));
                }
                let result = serde_json::from_slice(&line)
                    .map_err(|_| (13, 0))
                    .and_then(|frame| session.request(&frame));
                let reply = result.unwrap_or_else(|(e, i)| serde_json::json!([-1, e, i]));
                serde_json::to_writer(&mut out, &reply).map_err(|_| (11, 0))?;
                writeln!(out).map_err(ioerr)?;
                out.flush().map_err(ioerr)?;
            }
        }
        [mode] if mode == "p" => {
            let mut data = Vec::new();
            stdin.take(1 << 20).read_to_end(&mut data).map_err(ioerr)?;
            if data.len() == 1 << 20 {
                return Err((4, 0));
            }
            let bytes: Vec<u8> = serde_json::from_slice(&data).map_err(|_| (13, 0))?;
            if bytes.len() > LIMIT {
                return Err((4, LIMIT));
            }
            out.write_all(&bytes).map_err(ioerr)?;
        }
        [mode] if mode == "g" => {
            writeln!(out, "{}", compile(&input(stdin)?)?.graph()).map_err(ioerr)?
        }
        [mode] if mode == "n" => writeln!(out, "{}", frontier(&input(stdin)?)?).map_err(ioerr)?,
        [mode] if mode == "c" || mode == "s" => {
            let plan = compile(&input(stdin)?)?;
            if mode == "c" {
                writeln!(out, "{}", plan.artifact()).map_err(ioerr)?
            } else {
                for q in plan.reads() {
                    writeln!(out, "{q}").map_err(ioerr)?
                }
            }
        }
        [mode, path] if mode == "e" => {
            let plan = compile(&input(std::fs::File::open(path).map_err(ioerr)?)?)?;
            let mut line = Vec::new();
            let mut seen = false;
            loop {
                let mut remaining = 1 << 24;
                let mut answers = Vec::with_capacity(plan.reads().len());
                for k in 0..plan.reads().len() {
                    line.clear();
                    let n = (&mut stdin)
                        .take(remaining as u64)
                        .read_until(b'\n', &mut line)
                        .map_err(ioerr)?;
                    if n == 0 && k == 0 && seen {
                        return out.flush().map_err(ioerr);
                    }
                    if n == 0 || n == remaining {
                        return Err((9, k));
                    }
                    remaining -= n;
                    answers.push(serde_json::from_slice(&line).map_err(|_| (10, k))?);
                }
                seen = true;
                let values = plan.eval(&answers)?;
                serde_json::to_writer(&mut out, &values).map_err(|_| (11, 0))?;
                writeln!(out).map_err(ioerr)?;
                out.flush().map_err(ioerr)?;
                if plan.reads().is_empty() {
                    break;
                }
            }
        }
        _ => return Err((12, 0)),
    }
    out.flush().map_err(ioerr)
}
fn main() -> ExitCode {
    if let Err((e, i)) = run() {
        eprintln!("[{e},{i}]");
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
