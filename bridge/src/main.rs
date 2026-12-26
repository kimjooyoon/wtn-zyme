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

fn serve(host: &mut Host, mut input: impl BufRead, mut out: impl Write) -> io::Result<()> {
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
        let frame = serde_json::from_slice::<Value>(&buf).map_err(|_| (13, 0));
        if matches!(&frame,Ok(Value::Array(v)) if v.is_empty()) {
            serde_json::to_writer(
                &mut out,
                &(255, 5, serde_json::from_str::<Value>(PROTOCOL)?),
            )?;
        } else if let Ok(v) = &frame
            && v[0] == 41
        {
            match host.feedback(v) {
                Ok(v) => serde_json::to_writer(&mut out, &v)?,
                Err((code, i)) => serde_json::to_writer(&mut out, &(-1, code, i))?,
            }
        } else {
            match frame.and_then(Request::parse).and_then(|r| host.execute(r)) {
                Ok(v) => serde_json::to_writer(&mut out, &v)?,
                Err((code, i)) => serde_json::to_writer(&mut out, &(-1, code, i))?,
            }
        }
        out.write_all(b"\n")?;
        out.flush()?;
    }
}

fn run() -> R<()> {
    let opts: Vec<_> = env::args().skip(1).collect();
    let [mode, dir, rest @ ..] = opts.as_slice() else {
        return Err((27, 0));
    };
    let scope = Scope::parse(
        match mode.as_str() {
            "4" => "3",
            "5" => "0",
            s => s,
        },
        rest,
    )?;
    let mut host = Host::open(Path::new(dir), scope)?;
    if mode == "4" {
        return host.block(io::stdin().lock(), io::BufWriter::new(io::stdout().lock()));
    }
    if mode == "5" {
        return host.balances(io::stdin().lock(), io::BufWriter::new(io::stdout().lock()));
    }
    serve(
        &mut host,
        io::stdin().lock(),
        io::BufWriter::new(io::stdout().lock()),
    )
    .map_err(|_| (11, 0))
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err((code, i)) => {
            eprintln!("[-1,{code},{i}]");
            ExitCode::FAILURE
        }
    }
}
