mod ledger;
mod rpc;
mod transport;
use std::{
    io::{self, BufRead, Read, Write},
    process::{Command, ExitCode, Stdio},
};
use wtn_zyme::{Fault, LIMIT, compile, frontier};
fn input(r: impl Read) -> Result<Vec<u8>, Fault> {
    let mut v = Vec::new();
    r.take(LIMIT as u64 + 1)
        .read_to_end(&mut v)
        .map_err(|_| (11, 0))?;
    Ok(v)
}
fn verify(query: &str) -> Result<(), Fault> {
    let mut child = Command::new("z3")
        .args(["-T:15", "-in"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| (34, 0))?;
    let sent = child
        .stdin
        .take()
        .ok_or((34, 0))?
        .write_all(query.as_bytes());
    let result = child.wait_with_output().map_err(|_| (34, 1))?;
    if sent.is_err() || !result.status.success() || result.stdout != b"unsat\n" {
        return Err((34, 2));
    }
    Ok(())
}

fn run() -> Result<(), Fault> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let mut stdin = io::stdin().lock();
    let mut out = io::BufWriter::new(io::stdout().lock());
    let ioerr = |_| (11, 0);
    match args.as_slice() {
        [mode, rest @ ..] if mode == "3" => return ledger::run(rest, input(stdin)?),
        [mode] if mode == "17" => return rpc::serve(stdin, out, None),
        [mode, profile, digest, file] if mode == "17" && profile == "741" => {
            return rpc::serve(stdin, out, Some((digest, file)));
        }
        [mode, rest @ ..] if mode == "20" => wtn_zyme::author::run(rest, stdin, &mut out)?,
        [mode, priority, program, arguments @ ..] if mode == "19" => {
            let p = priority.parse::<u8>().map_err(|_| (27, 0))?;
            let code = wtn_zyme::checks::queue::native(p, program, arguments)?;
            if code != 0 {
                std::process::exit(code)
            }
        }
        [mode] if mode == "18" => {
            let data = input(stdin)?;
            if data.len() > LIMIT {
                return Err((4, LIMIT));
            }
            let args: Vec<serde_json::Value> =
                serde_json::from_slice(&data).map_err(|_| (13, 0))?;
            let rows = wtn_zyme::checks::queue::call(&args)?;
            serde_json::to_writer(&mut out, &rows).map_err(|_| (11, 0))?;
            writeln!(out).map_err(ioerr)?;
        }
        [mode, expected] if mode == "18" => {
            let row = wtn_zyme::checks::queue::worker(expected)?;
            writeln!(out, "{row}").map_err(ioerr)?;
            if row[3] != "passed" {
                out.flush().map_err(ioerr)?;
                return Err((31, 0));
            }
        }
        [] => return transport::serve(true, false, None, stdin, out),
        [mode, rest @ ..] if matches!(mode.as_str(), "0" | "1") && rest.len() <= 1 => {
            return transport::serve(mode == "1", false, rest.first(), stdin, out);
        }
        [mode, path] if mode == "2" => return transport::stream(path, stdin, out),
        [mode] if matches!(mode.as_str(), "14" | "15") => {
            return transport::serve(mode == "15", true, None, stdin, out);
        }
        [mode, path] if mode == "13" || mode == "16" => {
            return transport::flow(path, mode == "16", stdin, out);
        }
        [mode] if mode == "11" => {
            let p = compile(&input(stdin)?)?;
            out.write_all(p.obligation(&p.wasm()?)?.as_bytes())
                .map_err(ioerr)?
        }
        [mode] if mode == "10" || mode == "12" => {
            let p = compile(&input(stdin)?)?;
            let wasm = p.wasm()?;
            if mode == "12" {
                verify(&p.obligation(&wasm)?)?;
            }
            out.write_all(&wasm).map_err(ioerr)?
        }
        [mode] if mode == "4" => {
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
        [mode] if mode == "5" => {
            writeln!(out, "{}", compile(&input(stdin)?)?.graph()).map_err(ioerr)?
        }
        [mode] if mode == "6" => writeln!(out, "{}", frontier(&input(stdin)?)?).map_err(ioerr)?,
        [mode] if mode == "7" || mode == "8" => {
            let plan = compile(&input(stdin)?)?;
            if mode == "7" {
                writeln!(out, "{}", plan.artifact()).map_err(ioerr)?
            } else {
                for q in plan.reads() {
                    writeln!(out, "{q}").map_err(ioerr)?
                }
            }
        }
        [mode, path] if mode == "9" => {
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
