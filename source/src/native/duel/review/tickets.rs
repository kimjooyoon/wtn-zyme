use super::{Result, Value, check, framing, hash, json, market};
use wtn_zyme::Agent;

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/review/tickets.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/Tickets.smt2",
    include_bytes!("../../../../../proof/ledger/Tickets.smt2"),
);

pub(super) fn profile(rows: &[Value], description: &mut Value) -> Result<Value> {
    let host = &rows.first().ok_or("table_empty")?[0];
    let mut owners: Vec<(usize, &Value)> = Vec::new();
    let mut slots = Vec::with_capacity(rows.len());
    let mut calls = Vec::new();
    let mut valid = 0usize;
    for (i, r) in rows.iter().enumerate() {
        check(&r[0] == host, "table_host")?;
        if r[3].is_null() {
            slots.push(None);
            continue;
        }
        valid += 1;
        let slot = match owners.iter().position(|(p, _)| rows[*p][1] == r[1]) {
            Some(j) => {
                let (p, t) = owners[j];
                check(rows[p][2] == r[2] && t == &r[3], "table_alias")?;
                j
            }
            None => {
                let j = owners.len();
                owners.push((i, &r[3]));
                calls.push((i, &r[2]));
                j
            }
        };
        slots.push(Some(slot));
    }
    let decision = description[0].clone();
    check(
        decision[0] == rows.len() && decision[1] == valid && valid > calls.len(),
        "table_domain",
    )?;
    let binding = json!([host, hash(market::IMAGE)]);
    let reviews = rows.iter().map(|r| &r[1]).collect::<Vec<_>>();
    let mut agent = Agent::open(None).map_err(|_| "table_agent")?;
    let reply = agent
        .request(&json!([74, binding, reviews, 262144]))
        .map_err(|_| "table_compile")?;
    let body = json!([owners, slots]);
    let n = serde_json::to_vec(&body)?.len();
    let mut material = b"zyme.tickets.1\0".to_vec();
    serde_json::to_writer(&mut material, &(&binding, reviews))?;
    serde_json::to_writer(&mut material, &body)?;
    check(
        reply
            == json!([
                74,
                hash(&material),
                rows.len(),
                calls.len(),
                valid,
                n,
                body,
                false
            ]),
        "table_projection",
    )?;
    let packet = framing::frames(&calls)?;
    description[0][1] = calls.len().into();
    description[0][3] = packet.len().into();
    description[4] = hash(&packet).into();
    Ok(json!([
        74,
        hash(PROOF.1),
        reply[1],
        [decision[0], decision[1], calls.len()],
        [decision[2], decision[3], packet.len()],
        [
            serde_json::to_vec(&rows.iter().map(|r| &r[3]).collect::<Vec<_>>())?.len(),
            n
        ]
    ]))
}
