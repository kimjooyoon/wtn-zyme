use super::{Discovery, N, R, Value, digits, history, json, read, requests};
use crate::award::{DISCOVERY_PIN, WTN};
use sha2::{Digest, Sha256};

fn pin(scope: [u64; 3], budget: [u64; 5], base: &[[u64; 4]], rows: &[[u64; 7]]) -> String {
    let mut digest = Sha256::new();
    digest.update(b"zyme.discovery_basis.1");
    digest.update(WTN);
    digest.update(DISCOVERY_PIN);
    for word in scope
        .iter()
        .chain(&budget)
        .chain(&[base.len() as u64, rows.len() as u64])
        .chain(base.as_flattened())
        .chain(rows.as_flattened())
    {
        digest.update(word.to_le_bytes());
    }
    hex::encode(digest.finalize())
}

fn align(rows: &mut [[u64; 7]], tickets: &[u64]) -> R<()> {
    for (i, &ticket) in tickets.iter().enumerate() {
        let offset = rows[i..]
            .iter()
            .position(|r| r[4] == ticket)
            .ok_or((27, i))?;
        rows.swap(i, i + offset);
    }
    Ok(())
}

fn seen(base: &[[u64; 4]], rows: &[[u64; 7]], codes: &[u8]) -> String {
    rows.iter()
        .enumerate()
        .map(|(i, row)| {
            let matches = |r: &[u64]| r[0] == row[0] || r[1] == row[1];
            let known = base.iter().any(|r| matches(r))
                || rows[..i]
                    .iter()
                    .zip(codes)
                    .any(|(r, &code)| code == 3 && matches(r));
            if known { '1' } else { '0' }
        })
        .collect()
}

pub(in crate::award) fn schedule(
    scope: &Value,
    budget: &Value,
    prior: &Value,
    rows: &Value,
    basis: Option<&Value>,
) -> R<Value> {
    let mut revision = [0; 3];
    read(scope, &mut revision, 0)?;
    if revision.contains(&0) {
        return Err((27, 0));
    }
    let mut terms = [0; 5];
    read(budget, &mut terms, 1)?;
    let mut base = [[0; 4]; N];
    let n = history(prior, &mut base, 2)?;
    let base = &base[..n];
    let mut input = [[0; 7]; N];
    let rows = requests(rows, &mut input, 3)?;
    let mut tickets = [0; N];
    let tickets = &mut tickets[..rows.len()];
    for (i, row) in rows.iter().enumerate() {
        if row[4] == 0 || tickets[..i].contains(&row[4]) || row[6] > 127 {
            return Err((27, i));
        }
        tickets[i] = row[4];
    }
    let Some(basis) = basis else {
        Discovery::load(base)?;
        return Ok(json!([
            1,
            revision,
            tickets,
            pin(revision, terms, base, rows)
        ]));
    };
    let Some([version, source, order, digest]) = basis.as_array().map(Vec::as_slice) else {
        return Err((27, 4));
    };
    if version.as_u64() != Some(1) || source != scope {
        return Err((27, 4));
    }
    read(order, tickets, 4)?;
    align(rows, tickets)?;
    if digest != &pin(revision, terms, base, rows) {
        return Err((27, 4));
    }
    let (codes, [gross, fee, net]) = Discovery::order(base, terms, rows)?;
    let decisions = &codes[..rows.len()];
    Ok(json!([
        "synthetic",
        digits(decisions),
        seen(base, rows, decisions),
        gross,
        fee,
        net,
        false
    ]))
}
