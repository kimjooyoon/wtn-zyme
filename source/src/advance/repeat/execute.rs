use super::{Graph, Index, Result, Value, gate, hash, json, optimize, require};
use std::{
    io::{self, Write},
    path::Path,
};
use wtn_zyme::{Agent, preview::Rows};

#[cfg(test)]
mod tests;

pub(crate) const FILE: &str = "wtn-zyme/source/src/advance/repeat/execute.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/replica_execute.smt2",
    include_bytes!("../../../../proof/ledger/replica_execute.smt2"),
);

pub(crate) fn verify(r: &Value, code: &[u8]) -> Result<Vec<u8>> {
    let [_, n, expected] = optimize::sizes(r)?;
    let indexed = match r[3].as_u64() {
        Some(0) if r[4].is_string() => false,
        Some(1) if r[4].is_null() => true,
        _ => return Err("run_arm".into()),
    };
    require(code.len() == n && r[7][1] == hash(code), "run_code")?;
    let mut out = Vec::with_capacity(expected);
    let mut pages = 0;
    for line in code
        .strip_suffix(b"\n")
        .ok_or("run_lf")?
        .split(|&c| c == 10)
    {
        require(pages < 512 && line.len() <= 262144 + 64, "run_page")?;
        let response = if line.starts_with(b"[71,") {
            Agent::stream_bundle(line)
        } else if line.starts_with(b"[64,106,") || (indexed && line.starts_with(b"[64,109,")) {
            Agent::stream_columns(line)
        } else {
            None
        }
        .ok_or("run_op")?;
        require(
            response.starts_with(b"[71,") && out.len() + response.len() < expected,
            "run_extent",
        )?;
        out.extend_from_slice(&response);
        out.push(10);
        pages += 1;
    }
    require(
        r[5][0] == pages && out.len() == expected && r[7][2] == hash(&out),
        "run_reply",
    )?;
    Ok(out)
}

fn token(epoch: &str, r: &Value) -> Result<String> {
    let mut id = hash(&serde_json::to_vec(&(
        "zyme.replica.reply.1",
        epoch,
        r,
        hash(PROOF.1),
    ))?);
    id.truncate(32);
    Ok(id)
}

pub(super) fn guide(index: &Index, args: &[Value]) -> Option<Vec<Value>> {
    if args.is_empty() {
        return Some(vec![
            json!(["hold", "host_input_required", ["replicate", "reply", "id"]]),
            json!(["work", ["replicate", "resident"]]),
        ]);
    }
    let [id] = args else { return None };
    let r = index.series[1].get(id.as_str()?)?.program.as_ref()?;
    Some(vec![
        json!(["pin", token(&index.epoch, r).ok()?, "arm", r[3]]),
        json!([
            "append_offline",
            85,
            id,
            r[6][1],
            r[6][2],
            "0|5|17",
            "input"
        ]),
        json!([
            "input",
            "path:71_or_84_lf",
            "-:stdin_71_for_0",
            "1:host_fixture_WTN_ZYME"
        ]),
        json!([0, "exact_reply_lf", 5, "jsonl", 17, "mcp"]),
        json!([
            "work",
            ["replicate", "reply", "pin", "page0", "start0", "take"]
        ]),
        json!([
            "76", "page", "start", "count", "unique", "next", "rows", false
        ]),
        json!(["sha256", r[7][2]]),
        json!([
            "authority",
            [],
            "dispatch",
            false,
            "retry",
            false,
            "synthetic",
            true
        ]),
    ])
}

pub(crate) struct Bound<'a> {
    pin: String,
    row: &'a Value,
    index: Rows<'a>,
}

impl<'a> Bound<'a> {
    fn new(epoch: &str, row: &'a Value, answer: &'a [u8]) -> Result<Self> {
        let index = Rows::index(answer).ok_or("run_index")?;
        require(row[5][0] == index.counts().len(), "run_count")?;
        Ok(Self {
            pin: token(epoch, row)?,
            row,
            index,
        })
    }

    pub(crate) fn pin(&self) -> &str {
        &self.pin
    }

    pub(crate) fn header(&self) -> Vec<Value> {
        vec![
            json!([self.pin]),
            json!([
                "arm",
                self.row[3],
                "pages",
                self.row[5][0],
                "B",
                self.row[6][2]
            ]),
            json!(["work", ["replicate", "reply", &self.pin, 0, 0, 1]]),
            json!(["task", self.row[1]]),
            json!([
                "76", "page", "start", "count", "unique", "next", "rows", false
            ]),
            json!(["sha256", self.row[7][2]]),
            json!([
                "authority",
                [],
                "dispatch",
                false,
                "retry",
                false,
                "synthetic",
                true
            ]),
        ]
    }

    pub(crate) fn select(
        &self,
        args: &[Value],
        cap: usize,
    ) -> Option<std::result::Result<Value, usize>> {
        let [pin, page, start, take] = args else {
            return None;
        };
        if *pin != self.pin {
            return None;
        }
        let pos = |v: &Value| usize::try_from(v.as_u64()?).ok();
        let (p, s, n) = (pos(page)?, pos(start)?, pos(take)?);
        let mut out = Vec::new();
        match self.index.select([p, s, n, cap], &mut out) {
            Ok(()) => Some(Ok(serde_json::from_slice(&out).ok()?)),
            Err((27, 5)) => Some(Err(
                if self.index.select([p, s, 1, 4096], &mut out).is_ok() {
                    out.len() + 1
                } else {
                    4097
                },
            )),
            _ => None,
        }
    }
}

fn from_bytes(r: &Value, input: Vec<u8>) -> Result<Vec<u8>> {
    let [_, n, _] = optimize::sizes(r)?;
    if input.len() == n && r[7][1] == hash(&input) {
        Ok(input)
    } else {
        optimize::build(r, &input)
    }
}

pub(super) fn open(
    g: &Graph,
    index: &Index,
    bin: &Path,
    row: &Value,
    rest: &[String],
) -> Result<bool> {
    let [id, code, reply, transport, input] = rest else {
        return Err("run_args".into());
    };
    require(row[1] == *id, "run_id")?;
    let limit = optimize::budget(row, code.parse()?, reply.parse()?)?;
    let answer = {
        let program = match input.as_str() {
            "1" => optimize::compile(
                bin,
                row,
                &[id.clone(), code.clone(), reply.clone(), input.clone()],
            )?,
            "-" if transport == "0" => optimize::compile(bin, row, &rest[..3])?,
            "-" => return Err("run_source".into()),
            file => from_bytes(row, gate::read(file, limit as u64)?)?,
        };
        verify(row, &program)?
    };
    let bound = Bound::new(&index.epoch, row, &answer)?;
    match transport.as_str() {
        "0" => {
            io::stdout().lock().write_all(&answer)?;
            Ok(true)
        }
        "5" => crate::serve_bound(g, Some(&bound)),
        "17" => crate::tool::serve_bound(g, Some(&bound)),
        _ => Err("run_transport".into()),
    }
}
