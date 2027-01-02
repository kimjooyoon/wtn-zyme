use super::{
    BAD, R, REVISION, Value, custody::evidence::item, distinct, hash, hexword, json, plan, summary,
};
use crate::checkpoint::{IMAGES, images};
use std::io::BufRead;

const HEADER: &str = "877d9c0b0f95ffba3d323d0c1fbc4dbfc76ff512b16d85eeaaef92168fd4f39d";
const LIMIT: usize = 8192;

pub(super) fn hint() -> Value {
    json!({"source":[17,88,3],"argv":"six retained handover pins","stdin":["plan","reviewed pq-cutover","observed pq-cutover"],
        "proof":"proof/ledger/cutover_images.smt2","scope":"reported_bytes_only","activation":false,"write":false})
}

pub fn cutover_contract() -> Value {
    let mut out = hint();
    out["wtn"] = json!(REVISION);
    out["encoding"] = json!("compact_sorted_json_lf_eof");
    out["max_row_bytes_including_lf"] = json!(LIMIT);
    out["ir"] = json!([
        "9 rows: 0 equal, 1 changed, 2 unknown",
        IMAGES,
        ["incomplete", "equal", "runtime", "base"]
    ]);
    held(out)
}

fn held(mut out: Value) -> Value {
    for k in ["verified", "activation", "ready", "sign", "write", "retry"] {
        out[k] = json!(false);
    }
    out["authority"] = json!([]);
    out["current"] = Value::Null;
    out["runtime"] = Value::Null;
    out["external_pins_authenticated"] = Value::Null;
    out
}

fn report(v: &Value, full: bool) -> R<Value> {
    let status = summary(v)?;
    let n = v.as_object().ok_or(BAD)?.len();
    if !full && n == 14 && v.get("artifact").is_none() && v.get("artifact_sha256").is_none() {
        return Ok(status);
    }
    if n != 16 || v.get("artifact").is_none() || v.get("artifact_sha256").is_none() {
        return Err(BAD);
    }
    if v["complete"] == false {
        if !v["artifact"].is_null() || !v["artifact_sha256"].is_null() {
            return Err(BAD);
        }
        return Ok(status);
    }
    let a = v["artifact"]
        .as_array()
        .filter(|r| r.len() == 5)
        .ok_or(BAD)?;
    if hash(&json!(&a[..4])) != HEADER || v["artifact_sha256"] != hash(&v["artifact"]) {
        return Err(BAD);
    }
    let rows = a[4].as_array().filter(|r| r.len() == 9).ok_or(BAD)?;
    for (i, r) in rows.iter().enumerate() {
        let m = &v["images"][i];
        if r.as_array().map(Vec::len) != Some(4)
            || r[0] != m[0]
            || r[1] != m[1]
            || r[2] != m[3]
            || r[3] != m[4]
            || !r[3].as_str().is_some_and(hexword)
        {
            return Err((27, i));
        }
    }
    Ok(status)
}

pub(super) fn inventory(v: &Value) -> R<Value> {
    report(v, false)
}

fn compare(pins: &Value, plan_row: &Value, reviewed: &Value, observed: &Value) -> R<Value> {
    if !distinct(pins, 6) || plan_row["candidate"] != *pins {
        return Err(BAD);
    }
    plan(plan_row)?;
    report(reviewed, true)?;
    if reviewed["complete"] != true || reviewed["artifact_sha256"] != pins[4] {
        return Err(BAD);
    }
    report(observed, true)?;
    let mut states = [0; 9];
    let mut changed = Vec::new();
    let mut unknown = Vec::new();
    for (i, state) in states.iter_mut().enumerate() {
        let before = &reviewed["images"][i];
        let after = &observed["images"][i];
        if (0..i).any(|k| reviewed["images"][k][4] == before[4]) {
            return Err((27, i));
        }
        if after[2] != "observed" {
            *state = 2;
            unknown.push(i);
        } else if after != before {
            *state = 1;
            changed.push(i);
        }
    }
    let code = images(&states)?;
    if (code == 1) != (observed["artifact_sha256"] == pins[4]) {
        return Err(BAD);
    }
    let (status, next) = match code {
        0 => ("unknown", "complete_inventory"),
        1 => ("equal", "verify_runtime_identity"),
        2 => ("changed", "review_runtime_and_plan"),
        3 => ("changed", "review_base_and_dependents"),
        _ => return Err(BAD),
    };
    Ok(held(
        json!({"scope":"reported_bytes_only","result":status,"changed":changed,"unknown":unknown,"next":next}),
    ))
}

pub(super) fn preview(arg: &Value) -> R<Value> {
    let [pins, p, r, o] = arg.as_array().ok_or(BAD)?.as_slice() else {
        return Err(BAD);
    };
    compare(pins, p, r, o)
}

pub fn cutover_compare(pins: &[String], mut input: impl BufRead) -> R<Value> {
    if pins.len() != 6 || !pins.iter().all(|s| hexword(s)) {
        return Err(BAD);
    }
    let p = item(&mut input, LIMIT)?;
    let r = item(&mut input, LIMIT)?;
    let o = item(&mut input, LIMIT)?;
    if !input.fill_buf().map_err(|_| BAD)?.is_empty() {
        return Err(BAD);
    }
    compare(&json!(pins), &p, &r, &o)
}
