use super::{Session, pipe};
use crate::{Result, Value, hash, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    process::Command,
    time::Instant,
};

mod decisions;
mod fixture;
mod plans;
mod report;
pub(super) mod retained;
mod slices;
mod verify;
mod volume;
mod witness;

type R<T> = std::result::Result<T, &'static str>;
const PROTOCOLS: [&str; 2] = ["2025-11-25", "2026-07-28"];

fn width(v: &Value) -> usize {
    serde_json::to_vec(v).unwrap().len()
}

fn stale(s: &str) -> String {
    format!("{}{}", if s.starts_with('a') { 'b' } else { 'a' }, &s[1..])
}

fn job(k: &str, op: &str, args: Value, want: Value) -> Value {
    json!({"key":k,"op":format!("body_{op}"),"args":args,"want":want})
}

fn expected(version: &str, method: &str, mut extra: Value) -> Value {
    extra["original"] = true.into();
    if method == "claims" {
        extra["include_text"] = true.into();
    }
    let mut v = json!({"method":method,"arguments":extra});
    if version == PROTOCOLS[0] {
        v["initialize"] = json!({"protocolVersion":version});
    } else {
        v["_meta"] = json!({"io.modelcontextprotocol/protocolVersion":version,"io.modelcontextprotocol/clientCapabilities":{}});
    }
    v
}

fn frames(rows: &[Value]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    for row in rows {
        serde_json::to_writer(&mut out, row)?;
        out.push(b'\n');
    }
    Ok(out)
}

fn temp() -> Result<Session> {
    let path = std::env::temp_dir().join(format!(
        "zyme-octets-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    ));
    fs::DirBuilder::new().mode(0o700).create(&path)?;
    Ok(Session(path))
}

#[derive(Default)]
struct Trace {
    batches: Vec<Value>,
    points: volume::Volumes,
    jobs: Vec<Value>,
}

impl Trace {
    fn call(
        &mut self,
        kind: &str,
        dir: &Path,
        cmd: &mut Command,
        requests: &[Value],
    ) -> Result<Vec<Value>> {
        let input = frames(requests)?;
        cmd.env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("LC_ALL", "C")
            .env("HOME", dir)
            .env("TMPDIR", dir)
            .env("LINES_KEYS", dir.join("keys"))
            .env("LINES_CACHE", dir.join("cache"))
            .current_dir(dir);
        let start = Instant::now();
        let out = pipe::exchange(cmd, &input, slices::MAX, "delivery_child")?;
        let ns = start.elapsed().as_nanos();
        let count = match kind {
            "wtn" => requests.iter().filter(|r| r.get("id").is_some()).count(),
            "zyme" => requests.len(),
            _ => return Err("delivery_arm".into()),
        };
        let answers = slices::decode(&out, count)?;
        self.batches.push(json!([
            kind,
            requests.len(),
            answers.len(),
            input.len(),
            out.len(),
            ns
        ]));
        Ok(answers)
    }
    fn tasks(&mut self, bin: &Path, jobs: &[Value]) -> Result<Vec<Value>> {
        let requests = verify::queries(jobs);
        let session = temp()?;
        let answers = self.call("zyme", &session.0, Command::new(bin).arg("0"), &requests)?;
        let rows = verify::verify(jobs, &answers)?;
        self.points.add(jobs, &requests, &answers)?;
        self.jobs.extend_from_slice(jobs);
        Ok(rows)
    }
}

pub(super) fn capture(zyme: &Path, detailed: bool) -> Result<Value> {
    let (actual, mut run, _) = verified(zyme)?;
    if detailed {
        run["verified"] = actual;
        Ok(run)
    } else {
        eprintln!("{run}");
        Ok(actual)
    }
}

pub(super) fn verified(zyme: &Path) -> Result<(Value, Value, Vec<Value>)> {
    let zyme = zyme.canonicalize()?;
    let wtn = PathBuf::from(std::env::var_os("WTN").ok_or("wtn_bin")?).canonicalize()?;
    let (ledger, rows) = fixture::build();
    let pin = hash(ledger.as_bytes());
    let mut trace = Trace::default();
    let mut proof = trace.tasks(&zyme, &plans::setup(&rows, &pin))?;
    let mut seen = Vec::new();
    let mut oracle = Vec::new();
    let mut compare = Vec::new();
    for version in PROTOCOLS {
        let requests = plans::rpc(version, &proof)?;
        for role in ["p", "maker", "anonymous"] {
            let session = temp()?;
            let dir = &session.0;
            fs::write(dir.join("market.deals"), &ledger)?;
            fs::write(dir.join("market.needs"), [])?;
            let mut cmd = Command::new(&wtn);
            cmd.arg(dir).arg("mcp");
            if role != "anonymous" {
                cmd.args(["--as", role]);
            }
            let answers = trace.call("wtn", dir, &mut cmd, &requests)?;
            let w = witness::witness(version, role, &pin, &rows, &requests, &answers)?;
            if fs::read(dir.join("market.deals"))? != ledger.as_bytes()
                || !fs::read(dir.join("market.needs"))?.is_empty()
            {
                return Err("delivery_mutation".into());
            }
            for a in &answers {
                let result = &a["result"];
                oracle.push(json!([
                    version,
                    role,
                    a["id"],
                    result["structuredContent"],
                    result["isError"] == true,
                    result["resultType"]
                ]));
            }
            compare.extend(decisions::compare(&w)?);
            seen.push(w);
        }
    }
    let checked = trace.tasks(&zyme, &compare)?;
    let mut next = Vec::new();
    for w in &seen {
        next.extend(report::join(w, &checked)?);
    }
    proof.extend(checked);
    proof.extend(trace.tasks(&zyme, &next)?);
    let mut actual = report::report(&seen, &proof)?;
    actual["source"] = json!(super::review::wtn_pin()?);
    actual["sha256"] =
        json!({"ledger":pin,"wtn":hash(&frames(&oracle)?),"zyme":hash(&frames(&proof)?)});
    let fixed: Value = serde_json::from_str(include_str!("../../../ci/bulk.json"))?;
    let mut want = fixed["original"].clone();
    want.as_object_mut().ok_or("delivery_pin")?.remove("append");
    if actual != want {
        return Err("delivery_parity".into());
    }
    let points = trace.points.finish(&actual)?;
    let run = json!({
        "v":1,"batches":trace.batches,
        "batch_fields":["arm","inputs","outputs","input_frame_bytes","output_frame_bytes","wall_ns"],
        "operations":points,"fields":["cases","canonical_request_bytes","canonical_response_bytes"],
        "paired":false,"promote":false,"authority":[]});
    Ok((actual, run, trace.jobs))
}
