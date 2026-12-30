mod judgment;
mod native;
mod packet;
mod scope;

use native::Host;
use packet::Request;
use scope::Scope;
use serde_json::Value;
use std::{
    env,
    io::{self, BufRead, Read, Write},
    path::Path,
    process::ExitCode,
};

type Revision = [u8; 32];
type R<T> = Result<T, wtn_zyme::Fault>;
const PROTOCOL: &str = include_str!("../protocol.json");
const LIMIT: u64 = 1 << 24;

fn send(out: &mut impl Write, answer: R<impl serde::Serialize>) -> io::Result<()> {
    match answer {
        Ok(v) => serde_json::to_writer(out, &v)?,
        Err((code, i)) => serde_json::to_writer(out, &(-1, code, i))?,
    }
    Ok(())
}

fn respond(host: &mut Host, request: R<Request>, out: &mut impl Write) -> io::Result<()> {
    match request {
        Ok(r) if r.mode == 0 => send(out, host.snapshot(&r)),
        Ok(r) => match host.publish(&r) {
            Ok(Some(reply)) => send(out, Ok(reply)),
            Ok(None) => send(out, host.execute(&r)),
            Err(e) => send(out, Err::<(), _>(e)),
        },
        Err(e) => send(out, Err::<(), _>(e)),
    }
}

fn serve(
    host: &mut Host,
    pin: Option<&str>,
    mut input: impl BufRead,
    mut out: impl Write,
) -> io::Result<()> {
    let mut active = None;
    let mut buf = vec![];
    loop {
        buf.clear();
        let n = input.by_ref().take(LIMIT).read_until(b'\n', &mut buf)?;
        if n == 0 {
            return Ok(());
        }
        if n as u64 >= LIMIT {
            writeln!(out, "[-1,4,0]")?;
            return out.flush();
        }
        if pin.is_none()
            && let Some(request) = Request::direct(&buf)
        {
            respond(host, request, &mut out)?;
            out.write_all(b"\n")?;
            out.flush()?;
            continue;
        }
        let frame = serde_json::from_slice::<Value>(&buf).map_err(|_| (13, 0));
        if matches!(&frame,Ok(Value::Array(v)) if v.is_empty()) {
            serde_json::to_writer(
                &mut out,
                &(255, 5, serde_json::from_str::<Value>(PROTOCOL)?),
            )?;
        } else if pin.is_none() && !matches!(&frame,Ok(v) if v[0]==41) {
            respond(host, frame.and_then(Request::parse), &mut out)?;
        } else {
            let answer = frame.and_then(|v| {
                if let Some(pin) = pin {
                    if v[0] == 49 && active.is_none() {
                        let flow = wtn_zyme::Agent::pinned_flow(pin, &v)?;
                        let key = v[1].clone();
                        active = Some((key.clone(), flow));
                        return Ok(serde_json::json!([49, key, pin]));
                    }
                    if v[0] == 40
                        && let Some((key, flow)) = &active
                        && *key == v[3]
                    {
                        return host.feedback(&v, Some(flow));
                    }
                    if v != serde_json::json!([0]) {
                        return Err((18, 0));
                    }
                } else if v[0] == 41 {
                    return host.feedback(&v, None);
                }
                let reply = host.execute(&Request::parse(v)?)?;
                Ok(serde_json::json!(reply))
            });
            send(&mut out, answer)?;
        }
        out.write_all(b"\n")?;
        out.flush()?;
    }
}

fn entry() -> R<bool> {
    let opts: Vec<_> = env::args().skip(1).collect();
    if env!("CARGO_BIN_NAME") == "wtn-zyme-stage" {
        let [mode, dir, words @ ..] = opts.as_slice() else {
            return Err((27, 0));
        };
        if mode != "145" {
            return Err((27, 0));
        }
        return Host::commit_session(
            Path::new(dir),
            words,
            io::stdin().lock(),
            io::BufWriter::new(io::stdout().lock()),
        );
    }
    if env!("CARGO_BIN_NAME") == "wtn-zyme-bridge"
        && let [mode, dir, words @ ..] = opts.as_slice()
        && matches!(
            mode.as_str(),
            "114" | "128" | "131" | "136" | "142" | "149" | "151" | "152" | "154"
        )
    {
        let out = io::BufWriter::new(io::stdout().lock());
        let input = io::stdin().lock();
        return match mode.as_str() {
            "154" => Host::commit_order(Path::new(dir), words, input, out),
            "152" => Host::forecast_chain(dir, words, input, out),
            "151" => Host::record_forecast(dir, words, input, out),
            "149" => Host::forecast(dir, words, input, out),
            "142" => Host::commit_snapshot(Path::new(dir), words, input, out),
            "136" => Host::commit_matrix(Path::new(dir), words, input, out),
            "131" => Host::commit_window_program(Path::new(dir), words, input, out),
            "128" => Host::commit_windows(Path::new(dir), words, input, out),
            "114" => Host::commit_events(Path::new(dir), words, input, out),
            _ => Err((27, 0)),
        };
    }
    run(&opts)?;
    Ok(true)
}

fn run(opts: &[String]) -> R<()> {
    if env!("CARGO_BIN_NAME") == "wtn-zyme-bridge"
        && opts
            .first()
            .is_some_and(|s| matches!(s.as_str(), "99" | "100"))
    {
        return Host::expand_cycle(
            opts,
            io::stdin().lock(),
            io::BufWriter::new(io::stdout().lock()),
        );
    }
    let [mode, dir, rest @ ..] = opts else {
        return Err((27, 0));
    };
    let program = env!("CARGO_BIN_NAME") == "wtn-zyme-program";
    let claims = env!("CARGO_BIN_NAME") == "wtn-zyme-claim";
    if claims && mode == "96" {
        let [digest, policy, words @ ..] = rest else {
            return Err((27, 2));
        };
        let mut expected = [0; 32];
        hex::decode_to_slice(digest, &mut expected).map_err(|_| (27, 2))?;
        return Host::market_session(
            Path::new(dir),
            Scope::parse("3", words)?,
            expected,
            policy.as_bytes(),
            io::stdin().lock(),
            io::BufWriter::new(io::stdout().lock()),
        );
    }
    if claims && matches!(mode.as_str(), "82" | "84" | "90" | "94") {
        let [digest, words @ ..] = rest else {
            return Err((27, 2));
        };
        let mut expected = [0; 32];
        hex::decode_to_slice(digest, &mut expected).map_err(|_| (27, 2))?;
        let dir = Path::new(dir);
        let scope = Scope::parse("3", words)?;
        let input = io::stdin().lock();
        let draft = if mode == "90" || mode == "94" {
            Host::read_market(dir, scope, expected, mode == "94", input)?
        } else {
            Host::plan_claims(dir, scope, expected, mode == "84", input)?
        };
        let mut out = io::BufWriter::new(io::stdout().lock());
        serde_json::to_writer(&mut out, &draft).map_err(|_| (11, 0))?;
        return out.flush().map_err(|_| (11, 0));
    }
    if program != matches!(mode.as_str(), "78" | "101")
        || claims != matches!(mode.as_str(), "80" | "86" | "88" | "92")
        || (!program && !claims && env!("CARGO_BIN_NAME") != "wtn-zyme-bridge" && mode != "76")
    {
        return Err((27, 0));
    }
    if matches!(mode.as_str(), "120" | "121" | "146" | "150" | "153") {
        let root = Path::new(dir);
        let input = io::stdin().lock();
        let out = io::stdout().lock();
        return match mode.as_str() {
            "120" => Host::read_history(root, rest, input, out),
            "121" => Host::read_pick(root, rest, input, out),
            "146" => Host::read_join(root, rest, input, out),
            "150" => Host::reconcile(root, rest, input, out),
            "153" => Host::replies(root, rest, input, out),
            _ => Err((27, 0)),
        };
    }
    if mode == "117" {
        return Host::observe_events(
            Path::new(dir),
            rest,
            io::stdin().lock(),
            io::stdout().lock(),
        );
    }
    if matches!(
        mode.as_str(),
        "126" | "127" | "130" | "135" | "138" | "140" | "141"
    ) {
        return Host::phase_sweep(
            mode,
            Path::new(dir),
            rest,
            io::stdin().lock(),
            io::stdout().lock(),
        );
    }
    if matches!(mode.as_str(), "103" | "112" | "125") {
        let [tag, words @ ..] = rest else {
            return Err((27, 2));
        };
        let mut digest = [0; 32];
        hex::decode_to_slice(tag, &mut digest).map_err(|_| (27, 2))?;
        if mode != "103" {
            return Host::phase_snapshot(
                Path::new(dir),
                Scope::read_claims(words)?,
                mode == "125",
                digest,
                io::stdin().lock(),
                io::BufWriter::new(io::stdout().lock()),
            );
        }
        return Host::scatter(
            Path::new(dir),
            Scope::read_range(words)?,
            digest,
            io::stdin().lock(),
            io::BufWriter::new(io::stdout().lock()),
        );
    }
    if matches!(mode.as_str(), "77" | "98") {
        return Host::cycle_read(
            Path::new(dir),
            Scope::read_range(rest)?,
            mode == "98",
            io::stdin().lock(),
            io::BufWriter::new(io::stdout().lock()),
        );
    }
    if program || claims || matches!(mode.as_str(), "74" | "76" | "104" | "113") {
        let [digest, tag, words @ ..] = rest else {
            return Err((27, 2));
        };
        let mut expected = [0; 32];
        let mut binding = [0; 32];
        hex::decode_to_slice(digest, &mut expected).map_err(|_| (27, 2))?;
        hex::decode_to_slice(tag, &mut binding).map_err(|_| (27, 3))?;
        let scope = Scope::parse("3", words)?;
        if !scope.writable() {
            return Err((18, 0));
        }
        if program || claims || matches!(mode.as_str(), "104" | "113") {
            let submit = if mode == "113" {
                Host::commit_phases
            } else if mode == "104" {
                Host::commit_map
            } else if mode == "92" {
                Host::commit_market
            } else if mode == "88" {
                Host::commit_approved
            } else if mode == "86" {
                Host::commit_selection
            } else if claims {
                Host::commit_claims
            } else if mode == "101" {
                Host::commit_program::<true>
            } else {
                Host::commit_program::<false>
            };
            return submit(
                Path::new(dir),
                scope,
                expected,
                binding,
                io::stdin().lock(),
                io::BufWriter::new(io::stdout().lock()),
            );
        }
        return Host::commit_view(
            Path::new(dir),
            scope,
            if mode == "76" { 76 } else { 74 },
            expected,
            binding,
            io::stdin().lock(),
            io::BufWriter::new(io::stdout().lock()),
        );
    }
    if matches!(mode.as_str(), "70" | "72") {
        let [digest, words @ ..] = rest else {
            return Err((27, 2));
        };
        let mut expected = [0; 32];
        hex::decode_to_slice(digest, &mut expected).map_err(|_| (27, 2))?;
        let scope = Scope::parse("3", words)?;
        if !scope.writable() {
            return Err((18, 0));
        }
        return Host::open(Path::new(dir), scope)?.matched_add(
            mode == "72",
            expected,
            io::stdin().lock(),
            io::stdout().lock(),
        );
    }
    let (pin, rest) = match (mode.as_str(), rest) {
        ("10", [key, scope @ ..])
            if key.len() == 64 && key.bytes().all(|b| b.is_ascii_hexdigit()) =>
        {
            (Some(key.as_str()), scope)
        }
        ("10", _) => return Err((27, 2)),
        _ => (None, rest),
    };
    let scope = Scope::parse(
        match mode.as_str() {
            "69" if rest.is_empty() => "0",
            "69" => "3",
            "4" | "6" | "10" => "3",
            "5" | "7" | "71" | "73" | "75" => "0",
            s => s,
        },
        rest,
    )?;
    let mut host = Host::open(Path::new(dir), scope)?;
    if matches!(mode.as_str(), "71" | "73" | "75") {
        return host.matched_read(
            mode != "71",
            mode == "75",
            io::stdin().lock(),
            io::BufWriter::new(io::stdout().lock()),
        );
    }
    if mode == "69" {
        return host.tape(io::stdin().lock(), io::BufWriter::new(io::stdout().lock()));
    }
    if matches!(mode.as_str(), "4" | "6") {
        return host.block(
            mode == "6",
            io::stdin().lock(),
            io::BufWriter::new(io::stdout().lock()),
        );
    }
    if matches!(mode.as_str(), "5" | "7") {
        return host.balances(
            mode == "7",
            io::stdin().lock(),
            io::BufWriter::new(io::stdout().lock()),
        );
    }
    serve(
        &mut host,
        pin,
        io::stdin().lock(),
        io::BufWriter::new(io::stdout().lock()),
    )
    .map_err(|_| (11, 0))
}

fn main() -> ExitCode {
    match entry() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err((code, i)) => {
            eprintln!("[-1,{code},{i}]");
            ExitCode::FAILURE
        }
    }
}
