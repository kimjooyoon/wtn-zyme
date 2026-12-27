use super::restart::{digest, push, reject};
use super::{Result, Value, check, hash, json};
pub(in crate::native::duel) mod cache;
mod delta;
pub(in crate::native) mod host;
mod index;
mod proof;
pub(crate) mod view;
use std::time::Instant;
use wtn_zyme::Agent;

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/columns/lookup.rs";
pub(in crate::native::duel) const PROOF: (&str, &[u8]) = (
    "proof/ledger/lookup.smt2",
    include_bytes!("../../../../../proof/ledger/lookup.smt2"),
);
const ORIGINAL: &[u8] = include_bytes!("../../../../../ci/lookup.json");
#[cfg(test)]
mod tests;
pub(super) const DESIGN: &str = "51fdb077ee3bc6b0bf02d4a1df6b780782baf4ead23dad4c3a94f6c5a5a7fc95";
pub(super) const RESIDENT: &str =
    "733cdd494ce2edcc3b78a15796266bd45c0ff3114e3a5580522c284bfdecb2c4";
const TIMED: usize = 128;

pub(crate) fn family(f: &str) -> bool {
    matches!(f, "wtn-zyme#feature_index" | "wtn-zyme#feature_delta")
}

fn number(v: &Value) -> Result<usize> {
    Ok(usize::try_from(v.as_u64().ok_or("lookup_integer")?)?)
}

struct Data<'a> {
    raw: &'a Value,
    nodes: &'a [Value],
    paths: &'a [Value],
    symbols: &'a [Value],
    affected: &'a [Value],
    pin: usize,
}
impl<'a> Data<'a> {
    fn parse(v: &'a Value) -> Result<Self> {
        let list = |k: &str| v[k].as_array().map(Vec::as_slice).ok_or("lookup_rows");
        let wt = v["pins"][1].as_str().ok_or("lookup_wtn")?;
        let data = Self {
            raw: v,
            nodes: list("nodes")?,
            paths: list("paths")?,
            symbols: list("symbols")?,
            affected: list("affected")?,
            pin: usize::from_str_radix(wt.get(..8).ok_or("lookup_pin")?, 16)?,
        };
        check(
            data.paths.len() == 5
                && data.nodes.len() == 12
                && data.symbols.len() == 8
                && data.affected.len() == 32,
            "lookup_scope",
        )?;
        Ok(data)
    }
    fn hit(&self, mask: usize) -> Result<Vec<usize>> {
        Ok(serde_json::from_value(
            self.affected.get(mask).ok_or("lookup_mask")?.clone(),
        )?)
    }
}

fn page(
    jobs: &mut Vec<Value>,
    op: &str,
    base: Value,
    domain: Value,
    values: Value,
    n: usize,
) -> Result<()> {
    let rows = values.as_array().ok_or("lookup_page")?;
    let cursor = |i| -> Result<Value> {
        if i == 0 || i >= rows.len() {
            return Ok(Value::Null);
        }
        Ok(json!([i, digest(&json!([domain, n, i]))?]))
    };
    for start in (0..rows.len().max(1)).step_by(n) {
        let end = (start + n).min(rows.len());
        let mut args = base.clone();
        args.as_array_mut()
            .ok_or("lookup_params")?
            .extend([json!(n), cursor(start)?]);
        push(
            jobs,
            op,
            args.clone(),
            json!({"page":&rows[start..end],"next":cursor(end)?}),
        );
        if start > 0 {
            if op == "fx_cursor" {
                args[1] = json!(number(&args[1])? + 1);
            } else {
                args[0][1] = json!(number(&args[0][1])? + 1);
            }
            reject(jobs, op, args);
        }
    }
    Ok(())
}

fn checked_source(raw: &[u8]) -> Result<Value> {
    let input = crate::record::record(raw)?;
    let layout = wtn_zyme::author::render(&input).map_err(|_| "lookup_format")?;
    check(layout == ORIGINAL, "lookup_original")?;
    Ok(input)
}

fn source() -> Result<Value> {
    if let Some(path) = std::env::var_os("ZYME_LOOKUP") {
        let raw = crate::gate::read(path.to_str().ok_or("lookup_path")?, 8192)?;
        let value = crate::record::record(&raw)?;
        if let Some([reference, receipt]) = value.as_array().map(Vec::as_slice) {
            cache::verify(receipt)?;
            return checked_source(&serde_json::to_vec(reference)?);
        }
        return checked_source(&raw);
    }
    crate::record::record(ORIGINAL)
}

pub(super) fn append(jobs: &mut Vec<Value>) -> Result<Value> {
    let original = source()?;
    let data = Data::parse(&original)?;
    let start = jobs.len();
    index::append(jobs, &data)?;
    delta::append(jobs, &data)?;
    let cases = &jobs[start..];
    let proof = proof::run(cases, &data)?;
    let mut kinds = [
        std::collections::BTreeSet::new(),
        std::collections::BTreeSet::new(),
    ];
    let mut denied = 0;
    for case in cases {
        let refusal = case["valid"] == false;
        denied += usize::from(refusal);
        kinds[usize::from(refusal)].insert(case["op"].as_str().ok_or("lookup_op")?);
    }
    check(
        kinds[0].len() == 20 && kinds[0] == kinds[1],
        "lookup_negatives",
    )?;
    Ok(
        json!({"proof":hash(PROOF.1),"reference":original,"refinement":proof,
        "rows":cases.len(),"denied":denied,"inputs":hash(&serde_json::to_vec(cases)?),
        "formal_timed":false,"source":"WTN.MCP.pinned+formal.find_checks+Zyme.derived_controls",
        "dispatch":false,"authority":[],"promote":false}),
    )
}

pub(super) fn design(base: &str, s: &Value) -> Result<String> {
    check(
        s["proof"] == hash(PROOF.1)
            && s["dispatch"] == false
            && s["promote"] == false
            && s["formal_timed"] == false,
        "lookup_proof",
    )?;
    digest(&json!(["zyme.columns.5", base, s]))
}

fn prefix_keys(s: &Value) -> Result<Value> {
    let mut keys = vec![];
    for (i, symbol) in s["reference"]["symbols"]
        .as_array()
        .ok_or("lookup_names")?
        .iter()
        .enumerate()
    {
        keys.push((symbol[0].as_str().ok_or("lookup_key")?, i + 1));
    }
    keys.sort_unstable();
    Ok(json!(keys))
}

pub(super) fn profile(s: Value) -> Result<Value> {
    let keys = prefix_keys(&s)?;
    let list = keys.as_array().ok_or("lookup_keys")?;
    let mut inputs = vec![];
    for (i, k) in list.iter().enumerate() {
        let args = json!([keys, [k[0]]]);
        let frame =
            Agent::column_frame(&json!([["fx_prefix", args]])).map_err(|_| "lookup_frame")?;
        inputs.push((
            serde_json::to_vec(&frame)?,
            serde_json::to_vec(
                &json!([71,1,[[{"authority":"none","dispatch":false,"preview":[[i,i+1]]}]]]),
            )?,
        ));
    }
    let mut times = Vec::new();
    for i in 0..TIMED + inputs.len() {
        let (bytes, answer) = &inputs[i % inputs.len()];
        let now = Instant::now();
        let observed = Agent::stream_columns(bytes).ok_or("lookup_timer")?;
        let ns = now.elapsed().as_nanos();
        check(&observed == answer, "lookup_prefix")?;
        if i >= inputs.len() {
            times.push(u64::try_from(ns)?);
        }
    }
    Ok(json!([s, times]))
}

pub(in crate::native::duel) fn p95(v: &Value) -> Result<u64> {
    let [_, times] = v.as_array().ok_or("lookup_clock")?.as_slice() else {
        return Err("lookup_fields".into());
    };
    let mut timed: Vec<u64> = serde_json::from_value(times.clone())?;
    check(
        timed.len() == TIMED && !timed.contains(&0),
        "lookup_samples",
    )?;
    timed.sort_unstable();
    Ok(timed[(TIMED * 95).div_ceil(100) - 1].div_ceil(1000))
}

pub(in crate::native::duel) fn evidence(v: &Value) -> Value {
    let s = &v[9][0];
    json!([
        "lookup",
        s["reference"]["pins"],
        s["inputs"],
        s["proof"],
        s["reference"]["graph"],
        s["refinement"]
    ])
}
