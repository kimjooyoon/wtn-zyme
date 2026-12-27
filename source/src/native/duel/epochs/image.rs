use crate::{Result, Value};
use serde_json::json;
use std::io::Write;

pub(super) const ADVANCE: &[u8] =
    b"deposit a2 27\nwithdraw a3 27\nwithdraw a5 105\ndeposit a0 87\ndeposit a6 1\nwithdraw a6 1\n";
pub(super) const LAST: u16 = 64;

pub(super) fn base() -> Vec<u8> {
    let mut image = Vec::new();
    for who in 0..=LAST {
        writeln!(image, "deposit a{who} {}", 100 + who).unwrap();
    }
    image.extend_from_slice(b"withdraw a0 100\n");
    image
}

pub(super) fn after() -> Vec<u8> {
    let mut all = base();
    all.extend_from_slice(ADVANCE);
    all
}

pub(super) fn asks() -> Vec<u8> {
    let mut rows = Vec::new();
    for id in 0..=LAST {
        writeln!(rows, "balance a{id}").unwrap();
    }
    rows
}

pub(super) fn root(raw: &[u8], rev: u64) -> Result<Value> {
    let mut input = std::str::from_utf8(raw)?.split_inclusive('\n');
    let mut rows = Vec::new();
    for id in 0..=LAST {
        let text = input
            .next()
            .ok_or("epoch_short")?
            .strip_suffix('\n')
            .ok_or("epoch_newline")?;
        let v: Value = serde_json::from_str(text)?;
        let amount = v["has"].as_u64().ok_or("epoch_balance")?;
        if v != json!({"who":format!("a{id}"),"has":amount,"held":[],"can_withdraw":null,"today":0})
        {
            return Err("epoch_row".into());
        }
        if amount > 0 {
            rows.push([u64::from(id), u64::from(id % 4), u64::from(id % 8), amount]);
        }
    }
    if input.next().is_some() {
        return Err("epoch_extra".into());
    }
    Ok(json!([1, rev, rows]))
}
