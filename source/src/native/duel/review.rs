use super::{Result, Value, check, hash, json, launch};
use std::path::Path;

#[cfg(test)]
mod adversary;
mod answer;
mod cases;
mod certificate;
pub(super) mod close;
mod decide;
pub(super) mod flights;
mod framing;
mod join;
mod market;
mod mixtures;
pub(super) mod paired;
pub(super) mod reopen;
mod scope;
pub(super) mod tickets;

pub(super) fn verify_pair(root: &Path, deals: &[u8], needs: &[u8]) -> Result<()> {
    market::pinned(&root.join("market.deals"), deals)?;
    market::pinned(&root.join("market.needs"), needs)?;
    Ok(())
}

pub(super) const ID: &str = "wtn-zyme#recovery_step.review_recovery_capsule";
pub(super) const PATH: &str = "wtn-zyme/source/src/native/duel/review.rs";
pub(super) const PROOF: (&str, &[u8]) = (
    "proof/ledger/cover.smt2",
    include_bytes!("../../../../proof/ledger/cover.smt2"),
);

fn receipts(bin: &Path, calls: &[(usize, &Value)], packet: &[u8]) -> Result<Vec<bool>> {
    if calls.is_empty() {
        check(packet.is_empty(), "review_empty")?;
        return Ok(Vec::new());
    }
    let dir = launch::fresh(market::IMAGE)?;
    let cmd = market::open(&dir.0, bin)?;
    let out = launch::capture(cmd, &dir.0, packet, 1 << 20)?;
    launch::image(&dir.0, market::IMAGE)?;
    check(out.status.success() && out.stderr.is_empty(), "review_host")?;
    answer::outcomes(&out.stdout, calls)
}

fn observe(bin: Option<&Path>, rows: &[Value]) -> Result<Value> {
    let mut inputs = Vec::with_capacity(rows.len());
    let mut expected = Vec::with_capacity(rows.len());
    for row in rows {
        let [host, buy, args, ticket] = row.as_array().ok_or("review_shape")?.as_slice() else {
            return Err("review_shape".into());
        };
        let input = json!([host, buy, args]);
        scope::verify(&input)?;
        inputs.push(input);
        expected.push(ticket.clone());
    }
    let mut full = Vec::with_capacity(inputs.len());
    let mut sent = Vec::new();
    let mut sparse = Vec::new();
    let mut tickets = Vec::new();
    for (i, input) in inputs.iter().enumerate() {
        full.push((i, &input[2]));
        if let Some(seal) = decide::ticket(input)? {
            sent.push(i);
            sparse.push((i, &input[2]));
            tickets.push(seal);
        }
    }
    let before = framing::frames(&full)?;
    let after = if sent.is_empty() {
        Vec::new()
    } else {
        framing::frames(&sparse)?
    };
    let active: Vec<_> = expected.iter().map(|v| !v.is_null()).collect();
    let aligned = join::align(&expected, &tickets, &sent)?;
    check(aligned == expected, "review_result")?;
    if let Some(bin) = bin {
        let ordinary = receipts(bin, &full, &before)?;
        let observed = receipts(bin, &sparse, &after)?;
        let dropped = certificate::compare(&ordinary, &sent, &observed, &active)?;
        check(dropped == full.len() - sent.len(), "review_dropped")?;
        for (i, approved) in ordinary.iter().enumerate() {
            if *approved {
                check(decide::baseline(&inputs[i])? == aligned[i], "review_ticket")?;
            }
        }
    }
    Ok(json!([
        [full.len(), sent.len(), before.len(), after.len()],
        hash(&serde_json::to_vec(&inputs)?),
        hash(&serde_json::to_vec(&aligned)?),
        hash(&before),
        hash(&after)
    ]))
}

pub(super) fn collect(bin: Option<&Path>) -> Result<Value> {
    let seed = cases::cases(32, 139)?;
    let mut rows = Vec::new();
    for stride in [0, 16, 4, 1] {
        rows.push(observe(bin, &mixtures::mix(&seed, stride, 139)?)?);
    }
    rows.push(observe(bin, &seed)?);
    Ok(json!({
        "v":1, "id":ID,"ledger":hash(market::IMAGE),"proof":hash(PROOF.1),
        "inputs":["valid","one_in_16","one_in_4","all_changed","ordered_triples"],
        "fields":["reads","kept","request_B","kept_request_B"],
        "rows":rows,"omission":"unknown_changed_terms","dispatch":false,
        "retry_payment":false,"promote":false,"authority":[]
    }))
}

pub(super) fn page(v: &Value) -> Result<Value> {
    let counts = v["rows"]
        .as_array()
        .ok_or("review_rows")?
        .iter()
        .map(|r| &r[0])
        .collect::<Vec<_>>();
    Ok(json!([
        "review",
        ID,
        v["fields"],
        v["inputs"],
        counts,
        v["omission"],
        "promote",
        false
    ]))
}

#[test]
fn forms_and_non_dispatch_are_bound_to_the_recovery_target() -> Result<()> {
    let r = collect(None)?;
    let p = page(&r)?;
    assert_eq!(p[1], ID);
    let calls: Vec<_> = p[4]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| json!([c[0], c[1]]))
        .collect();
    assert_eq!(
        json!(calls),
        json!([[32, 32], [32, 30], [32, 24], [32, 0], [96, 32]])
    );
    assert_eq!(p[4][0][2], p[4][0][3]);
    assert_eq!(p[4][3][3], 0);
    assert_eq!(r["retry_payment"], false);
    assert_eq!(r["authority"], json!([]));
    assert_eq!(r["promote"], false);
    Ok(())
}
