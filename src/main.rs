mod ledger;
mod rpc;
mod transport;
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, Read, Write},
    process::{Command, ExitCode, Stdio},
};
use wtn_zyme::{Agent, Fault, LIMIT, compile, frontier};
fn definition() -> Value {
    let number = json!({"type":"integer","minimum":0});
    json!({
        "name":"zyme",
        "description":"WTN. {} recent. q=?term searches all. q=?+goal ranks up to 3 graph paths with inspect calls. q=??key explains. Before create, call=task args=[match,name|terms|plan]. No implicit dispatch. tokens in bytes.",
        "inputSchema":{"type":"object","additionalProperties":false,"properties":{
            "q":{"type":"string","maxLength":64},
            "call":{"type":"string","maxLength":64},
            "args":{"type":["array","object"]},
            "ref":number,"get":number,"from":number,
            "at":{"type":"integer","minimum":0,"maximum":262144},
            "take":{"type":"integer","minimum":0,"maximum":64},
            "tokens":number,"remaining":number,"reserve":number
        }}
    })
}

fn evidence(dir: &std::path::Path, id: u64) -> Result<Option<Value>, Fault> {
    let path = dir.join(format!("{id}.json"));
    let m = match path.symlink_metadata() {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err((11, 0)),
    };
    if !m.is_file() || m.len() > rpc::LIMIT as u64 {
        return Err((31, 0));
    }
    if m.len() == 0 {
        return Ok(None);
    }
    let data = bounded(std::fs::File::open(path).map_err(|_| (11, 0))?)?;
    serde_json::from_slice(&data).map(Some).map_err(|_| (13, 0))
}

fn bounded(reader: impl Read) -> Result<Vec<u8>, Fault> {
    let mut data = Vec::new();
    reader
        .take(rpc::LIMIT as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|_| (11, 0))?;
    if data.len() > rpc::LIMIT {
        return Err((31, 0));
    }
    Ok(data)
}

fn impact(dir: &str, rev: &str, run: &str, job: &str) -> Result<Option<Value>, Fault> {
    use sha2::{Digest, Sha256};
    let dir = std::path::Path::new(dir);
    let mut agent = Agent::open(None)?;
    let schema = agent.request(&json!([60]))?;
    let mut rows = Vec::new();
    for id in schema[2].as_array().ok_or((31, 0))? {
        if let Some(row) = evidence(dir, id.as_u64().ok_or((31, 0))?)? {
            rows.push(json!([id, row]));
        }
    }
    if rows.is_empty() {
        return Ok(None);
    }
    let mut hash = Sha256::new();
    let mut file = std::env::current_exe()
        .and_then(std::fs::File::open)
        .map_err(|_| (11, 0))?;
    let mut buf = [0; 16384];
    loop {
        let n = file.read(&mut buf).map_err(|_| (11, 0))?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    let meta = json!([
        rev,
        hex::encode(hash.finalize()),
        evidence(dir, 21)?.ok_or((11, 21))?,
        run,
        job
    ]);
    let receipt = agent.request(&json!([60, meta, rows]))?;
    if receipt[0] != 60 || receipt[1].as_str().map(str::len) != Some(64) {
        return Err((31, 0));
    }
    Ok(Some(receipt))
}

fn managed() -> Result<Agent, Fault> {
    let mut agent = Agent::managed()?;
    let Some(dir) = std::env::var_os("ZYME_IMPACT") else {
        return Ok(agent);
    };
    let file = |id| evidence(std::path::Path::new(&dir), id)?.ok_or((11, 0));
    let receipt = file(35)?;
    let schema = agent.request(&json!([60]))?;
    let body = &receipt[2];
    if receipt[0] != 60 || schema[1] != body[0] || body[1][2] != file(21)? {
        return Err((31, 0));
    }
    let ids = schema[2].as_array().ok_or((31, 0))?;
    let pins = body[2]
        .as_array()
        .filter(|r| r.len() <= ids.len())
        .ok_or((31, 0))?;
    let mut input = vec![];
    for pin in pins {
        if !ids.contains(&pin[0]) {
            return Err((31, 0));
        }
        input.push(json!([pin[0], file(pin[0].as_u64().ok_or((31, 0))?)?]));
    }
    if agent.request(&json!([60, body[1], input]))? != receipt {
        return Err((31, 0));
    }
    Ok(agent)
}

fn serve_agent(
    input: impl BufRead,
    out: impl Write,
    profile: Option<(&str, &str)>,
) -> Result<(), Fault> {
    let mut agent = managed()?;
    if let Some((digest, path)) = profile {
        let info = std::fs::symlink_metadata(path).map_err(|_| (11, 0))?;
        if !info.is_file() || info.len() > 16384 {
            return Err((31, 0));
        }
        let mut buf = Vec::with_capacity(info.len() as usize);
        std::fs::File::open(path)
            .and_then(|f| f.take(16385).read_to_end(&mut buf))
            .map_err(|_| (11, 0))?;
        agent.bind_claim_profile(&buf, digest)?;
    }
    rpc::serve(input, out, definition(), |args| agent.tool(args))
}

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
        [mode, kind, rev] if mode == "60" && kind == "ordered_reuse" => {
            let input = bounded(stdin)?;
            let rows = serde_json::Deserializer::from_slice(&input)
                .into_iter::<Value>()
                .take(4097)
                .collect::<Result<Vec<_>, _>>()
                .map_err(|_| (13, 0))?;
            let receipt = Agent::open(None)?.request(&json!([60, kind, rev, rows]))?;
            if receipt[0] != 60 || receipt[1][0] != 189 {
                return Err((31, 0));
            }
            writeln!(out, "{receipt}").map_err(ioerr)?;
        }
        [mode, dir, rev, run, job] if mode == "60" => {
            if let Some(receipt) = impact(dir, rev, run, job)? {
                writeln!(out, "{receipt}").map_err(ioerr)?;
            }
        }
        [mode, op, rev, rest @ ..] if mode == "64" && matches!(op.as_str(), "138" | "140") => {
            use wtn_zyme::book::phase::{batch::snapshot, source};
            let number = |x: &str| {
                x.parse::<u64>()
                    .ok()
                    .filter(|n| n.to_string() == x)
                    .map(Value::from)
                    .ok_or((27, 3))
            };
            let rev = json!(rev);
            let v = match (op.as_str(), rest) {
                ("138", [reply, cap]) => {
                    snapshot::request(&rev, stdin, &number(reply)?, &number(cap)?)?
                }
                ("140", [cap]) => source::request(&rev, stdin, &number(cap)?)?,
                _ => return Err((27, 2)),
            };
            writeln!(out, "{v}").map_err(ioerr)?;
        }
        [m, op] if m == "64" && op == "144" => {
            wtn_zyme::book::fused::snapshot::stage::serve(stdin, &mut out)?
        }
        [m, op, args @ ..] if m == "64" && matches!(op.as_str(), "142" | "143") => {
            wtn_zyme::book::fused::snapshot::native(op, args, stdin, &mut out)?
        }
        [mode, op, tag, cap] if mode == "64" => {
            let opcode = match op.as_str() {
                "122" => wtn_zyme::book::fused::history::pick::PREFIX,
                "104" => wtn_zyme::book::fused::MODE,
                "113" => wtn_zyme::book::fused::PHASE,
                "114" => wtn_zyme::book::fused::events::OP,
                "128" => wtn_zyme::book::fused::windows::OP,
                "131" => wtn_zyme::book::fused::windows::PROGRAM,
                "136" => wtn_zyme::book::fused::matrix::OP,
                _ => return Err((12, 0)),
            };
            let max = cap.parse::<usize>().map_err(|_| (27, 3))?;
            let mut expected = [0; 32];
            hex::decode_to_slice(tag, &mut expected).map_err(|_| (27, 2))?;
            let data = input(stdin)?;
            if data.len() > LIMIT {
                return Err((4, LIMIT));
            }
            let frame: Value = serde_json::from_slice(&data).map_err(|_| (13, 0))?;
            if opcode == wtn_zyme::book::fused::history::pick::PREFIX {
                out.write_all(&wtn_zyme::book::fused::history::pick::release(
                    &frame, &expected, max,
                )?)
                .map_err(ioerr)?;
            } else {
                if frame.get(1) != Some(&Value::from(opcode)) {
                    return Err((27, 1));
                }
                let compiled = Agent::open(None)?.prepare_commit(&frame)?;
                out.write_all(&compiled.release(&expected, max)?)
                    .map_err(ioerr)?;
            }
        }
        [mode, rest @ ..] if mode == "3" => return ledger::run(rest, input(stdin)?),
        [mode] if mode == "17" => return serve_agent(stdin, out, None),
        [mode, profile, digest, file] if mode == "17" && profile == "741" => {
            return serve_agent(stdin, out, Some((digest, file)));
        }
        [mode, rest @ ..] if mode == "20" => wtn_zyme::author::run(rest, stdin, &mut out)?,
        [mode, action] if mode == "21" => {
            let mode = action.parse::<u64>().map_err(|_| (27, 0))?;
            let report = wtn_zyme::checks::cache::run(mode).map_err(ioerr)?;
            serde_json::to_writer(&mut out, &report).map_err(|_| (11, 0))?;
            writeln!(out).map_err(ioerr)?;
        }
        [mode, priority, program, arguments @ ..] if mode == "19" => {
            let p = priority.parse::<u8>().map_err(|_| (27, 0))?;
            let code = wtn_zyme::checks::queue::native(p, program, arguments)?;
            if code != 0 {
                std::process::exit(code)
            }
        }
        [mode, op, rev, lock, host] if mode == "18" && op == "1" => {
            let ticket = wtn_zyme::checks::queue::suites(rev, lock, host)?;
            writeln!(out, "{ticket}").map_err(ioerr)?;
        }
        [mode, op, ticket, rev] if mode == "18" && op == "2" => {
            let bytes = input(stdin)?;
            if bytes.len() > LIMIT {
                return Err((4, LIMIT));
            }
            let row: Value = serde_json::from_slice(&bytes).map_err(|_| (13, 0))?;
            wtn_zyme::checks::queue::verify_suites(ticket, rev, &row)?;
            writeln!(out, "{}", json!([62, ticket, rev, "passed"])).map_err(ioerr)?;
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
        [] => return transport::serve(1, false, None, stdin, out),
        [mode] if mode == "22" => return transport::serve(22, false, None, stdin, out),
        [mode, rest @ ..] if matches!(mode.as_str(), "0" | "1") && rest.len() <= 1 => {
            return transport::serve(u8::from(mode == "1"), false, rest.first(), stdin, out);
        }
        [mode, path] if mode == "2" => return transport::stream(path, stdin, out),
        [mode] if matches!(mode.as_str(), "14" | "15") => {
            return transport::serve(u8::from(mode == "15"), true, None, stdin, out);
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
