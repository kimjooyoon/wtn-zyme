use super::{
    BAD, BufRead, CustodyMessage, Digest, R, REVISION, SUITE, Sha256, Value, item, json, read,
};
use crate::{
    checkpoint::{OPENING, opening},
    library::hash,
};

const LENGTH: usize = 1_616_866;
const ARCHIVE: &str = "6690d70b7cb560559aad97ddf76082cbb449d76dfde083869064477b016ffd5f";
const RECEIPT: &str = "3d615266935f47503ff8bd101cbdf87c0593c8ac46df7b25fadfba49e18d0637";
pub(super) const RETIRING: &str =
    "3e49ec4138591c2b7143ae1b70a89f50653801d7b718956b8122e24913f2c070";
const MAX: usize = 1024;

pub(in crate::cutover::custody) fn hint() -> Value {
    json!({"source":[17,88,2],"wtn":REVISION,
        "native_argv":["wtn-asset","pq-custody","opening"],"argv":[17,88,2,0],
        "historical_height":1})
}

pub fn opening_contract() -> Value {
    let mut out = hint();
    let extra = json!({"stdin":["proof.parts concatenated","opening stdout LF","EOF or appointments + custody LF then EOF"],
        "archive":[LENGTH,ARCHIVE],"receipt":["compact_sorted_json_sha256_without_lf",RECEIPT,MAX],
        "suite":SUITE,"checks":"archive_and_opening_pins","append_records":[17,88,1],
        "excludes":["retirement_signatures","current_head","authority"],
        "retiring_roster_sha256":RETIRING,"bound_argv":super::custody_extended()["argv"],
        "ir":["height seals issued founder rewards free_issued free_founder free_rewards mint delta", OPENING],
        "proof":"proof/ledger/custody_opening.smt2","scope":"pinned_opening_only",
        "ledger_replayed":null,"authority":[],"write":false,"current":null,"ready":false,
        "sign":false,"retry":false,"activation":false});
    out.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    out
}

fn amounts(v: &Value) -> R<()> {
    let o = &v["opening"];
    let words = [
        &v["height"],
        &v["genesis_signatures"],
        &o["issued"]["earned"],
        &o["founder"]["earned"],
        &o["rewards"]["earned"],
        &o["issued"]["free"],
        &o["founder"]["free"],
        &o["rewards"]["free"],
        &v["mint"],
        &v["balance_delta"],
    ];
    let mut row = [0; 10];
    for (field, value) in row.iter_mut().zip(words) {
        *field = value.as_u64().ok_or(BAD)?;
    }
    if opening(&row)? != 1 {
        return Err(BAD);
    }
    Ok(())
}

pub(in crate::cutover::custody) fn preview(v: &Value) -> R<Value> {
    if hash(v) != RECEIPT {
        return Err(BAD);
    }
    amounts(v)?;
    Ok(
        json!({"basis":"pinned_receipt_only","archive_verified":false,"historical_height":1,
        "next":[17,88,2,0],"ledger_replayed":null,"issuer_authorized":null}),
    )
}

fn prefix(input: &mut impl BufRead, mut left: usize, archive: &str, receipt: &str) -> R<Value> {
    let mut digest = Sha256::new();
    while left > 0 {
        let part = input.fill_buf().map_err(|_| BAD)?;
        if part.is_empty() {
            return Err(BAD);
        }
        let n = left.min(part.len());
        digest.update(&part[..n]);
        input.consume(n);
        left -= n;
    }
    if hex::encode(digest.finalize()) != archive {
        return Err(BAD);
    }
    let v = item(input, MAX)?;
    if hash(&v) != receipt {
        return Err(BAD);
    }
    amounts(&v)?;
    Ok(v)
}

pub fn custody_opening(mut input: impl BufRead) -> R<Value> {
    prefix(&mut input, LENGTH, ARCHIVE, RECEIPT)?;
    if !input.fill_buf().map_err(|_| BAD)?.is_empty() {
        return Err(BAD);
    }
    Ok(
        json!({"basis":"pinned_archive_and_opening_bytes","scope":"pinned_opening_only","wtn":REVISION,
        "archive_bytes_matched":true,"opening_bytes_matched":true,"balances_checked":true,"historical_height":1,
        "signatures_verified":false,"ledger_replayed":null,"retiring_validators_verified":false,
        "current":null,"issuer_authorized":null,"ready":false,"authority":[],"write":false,
        "sign":false,"retry":false,"activation":false}),
    )
}

pub fn custody_bound(
    pins: &[String],
    retained: &str,
    at: [u64; 2],
    mut input: impl BufRead,
) -> R<([CustodyMessage; 14], [CustodyMessage; 7])> {
    let v = prefix(&mut input, LENGTH, ARCHIVE, RECEIPT)?;
    let (prior, live) = read(pins, retained, input, Some(at), Some(&v["opening"]))?;
    Ok((prior.try_into().map_err(|_| BAD)?, live))
}

#[cfg(test)]
#[path = "../../../../tests/capabilities/custody/fixture.rs"]
mod sample;

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufReader;

    #[test]
    fn matching_report_and_challenge_require_the_pinned_opening_and_retiring_roster() {
        for retired in [RETIRING, &"f".repeat(64)] {
            let mut p = sample::plan();
            p["statement"][11][0] = json!(retired);
            p["candidate"][5] = json!(sample::digest(&p["statement"]));
            let (v, _, _) = sample::packet_for(p, 100);
            let pins: Vec<String> = serde_json::from_value(v[0].clone()).unwrap();
            let bytes = format!("{}\n{}{}\n", v[4], v[5].as_str().unwrap(), v[6]);
            let check = |opening: Option<&Value>, time| {
                super::super::header(
                    &pins,
                    v[6]["challenge_sha256"].as_str().unwrap(),
                    &mut bytes.as_bytes(),
                    time,
                    opening,
                )
                .is_ok()
            };
            let at = Some([101, 1]);
            let original = &v[6]["opening"];
            assert!(check(None, at));
            assert_eq!(check(Some(original), at), retired == RETIRING);
            assert!(!check(Some(original), None));
            assert!(!check(Some(original), Some([190, 90])));
            for k in ["events", "checkpoint"] {
                let mut changed = original.clone();
                changed[k] = json!("d".repeat(64));
                assert!(!check(Some(&changed), at));
            }
        }
    }

    fn fixture() -> Value {
        let half = json!({"earned":5_000_000_000_000u64,"free":0});
        json!({"height":1,"genesis_signatures":3,"mint":0,"balance_delta":0,
            "opening":{"issued":{"free":0,"earned":10_000_000_000_000u64},"founder":half,"rewards":half}})
    }

    #[test]
    fn conservation_and_no_movement_across_all_fields() {
        let v = fixture();
        assert!(amounts(&v).is_ok());
        assert!(preview(&v).is_err());
        for path in [
            "/height",
            "/genesis_signatures",
            "/mint",
            "/balance_delta",
            "/opening/issued/free",
            "/opening/founder/free",
            "/opening/rewards/free",
            "/opening/issued/earned",
            "/opening/founder/earned",
            "/opening/rewards/earned",
        ] {
            for x in [
                Value::Null,
                json!(-1),
                json!(false),
                json!(u64::MAX),
                json!(v.pointer(path).unwrap().as_u64().unwrap() + 1),
            ] {
                let mut changed = v.clone();
                *changed.pointer_mut(path).unwrap() = x;
                assert!(amounts(&changed).is_err(), "{path}");
            }
        }
        let mut overflow = v;
        let huge = json!((1u64 << 63) + 5_000_000_000_000);
        for who in ["founder", "rewards"] {
            overflow["opening"][who]["earned"] = huge.clone();
        }
        assert!(amounts(&overflow).is_err());
    }

    #[test]
    fn archive_and_receipt_are_distinct_exact_frames() {
        let receipt = fixture();
        let archive = b"one\ntwo\x00three\r\nfour\nfive";
        let id = hex::encode(Sha256::digest(archive));
        let mut bytes = archive.to_vec();
        bytes.extend_from_slice(format!("{receipt}\n").as_bytes());
        let pin = hash(&receipt);
        let check = |mut buf: &[u8]| prefix(&mut buf, archive.len(), &id, &pin);
        for n in 0..bytes.len() {
            assert!(check(&bytes[..n]).is_err());
            let mut corrupt = bytes.clone();
            corrupt[n] ^= 1;
            assert!(check(&corrupt).is_err());
        }
        assert_eq!(check(&bytes), Ok(receipt.clone()));
        assert!(custody_opening(&bytes[..]).is_err());
        let mut long = bytes[..archive.len()].to_vec();
        long.extend([b' '; MAX]);
        long.extend_from_slice(&bytes[archive.len()..]);
        assert!(check(&long).is_err());
        for n in [1, 3, 7, archive.len(), bytes.len() + 1] {
            let mut framed = bytes.clone();
            framed.extend_from_slice(b"[]\n");
            let mut input = BufReader::with_capacity(n, &framed[..]);
            assert_eq!(
                prefix(&mut input, archive.len(), &id, &pin),
                Ok(receipt.clone())
            );
            assert_eq!(item(&mut input, 3), Ok(json!([])));
        }
    }
}
