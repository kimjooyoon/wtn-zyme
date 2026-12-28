use super::*;
use sha2::{Digest, Sha256};
use wtn_zyme::book::fused::recovery::{CAP, Check, MAX};

fn hash(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}
fn open(ticket: &Value) -> Check {
    let mut k = [0; 32];
    hex::decode_to_slice(ticket[2].as_str().unwrap(), &mut k).unwrap();
    Check::open(&ticket[3], &k).unwrap()
}

fn event(a: &mut Agent, base: &[u8]) -> (Value, Vec<u8>) {
    let info = all(a, json!(["show", "event_recovery"]));
    let mut q = info[2]["example"].clone();
    q[2] = json!(base.len());
    q[4][2] = json!(hex::encode(hash(base)));
    let ticket = a.request(&q).unwrap();
    let request = a.prepare_commit(&q[4]).unwrap();
    let mut digest = [0; 32];
    hex::decode_to_slice(q[3].as_str().unwrap(), &mut digest).unwrap();
    assert_eq!(
        ticket,
        request.recovery(base.len() as u64, &digest).unwrap()
    );
    let mut seal = [0; 32];
    hex::decode_to_slice(ticket[3][2][0][3].as_str().unwrap(), &mut seal).unwrap();
    let frame = request.release(&seal, usize::MAX).unwrap();
    let payload = frame[4 + u16::from_le_bytes([frame[2], frame[3]]) as usize..].to_vec();
    assert_eq!(hash(&payload), digest);
    (ticket, payload)
}

#[test]
fn observed_cuts_are_independent_of_following_appends() {
    let mut a = fresh();
    let mut log = b"deposit p 1\n".to_vec();
    let (first, bytes) = event(&mut a, &log);
    let at = log.len();
    log.extend(&bytes);
    let (second, suffix) = event(&mut a, &log);
    let mid = log.len();
    log.extend(&suffix);
    let raw = a.request(&json!([64, 117, [first, second]])).unwrap();
    let check = open(&raw);
    for n in 0..=log.len() {
        let s = &log[..n];
        let r = check.observe(s, n as u64, &hash(s)).unwrap();
        let f = |lo, hi| {
            if n == lo {
                0
            } else if n < hi {
                3
            } else if n == hi {
                1
            } else {
                2
            }
        };
        assert_eq!(r[2], json!([f(at, mid), f(mid, log.len())]));
        assert_eq!(
            r[5],
            if n < mid {
                0
            } else if n < log.len() {
                mid
            } else {
                log.len()
            }
        );
        assert_eq!(
            r[6],
            json!({"attribution":null,"authority":[],"dispatch":false,"durability":null,"retry":false})
        );
    }
    for i in 0..log.len() {
        let mut data = log.clone();
        data[i] ^= 1;
        let result = check
            .observe(&data[..], data.len() as u64, &hash(&data))
            .unwrap();
        assert_eq!(result[2], json!([if i < mid { 3 } else { 2 }, 3]));
    }
    assert!(
        check
            .observe(&log[1..], log.len() as u64, &hash(&log))
            .is_err()
    );
    assert!(check.observe(&log[..], log.len() as u64, &[0; 32]).is_err());
    for q in [
        json!([64, 117, [second, first]]),
        json!([64, 117, [first, first]]),
        json!([64, 117, []]),
    ] {
        assert!(a.request(&q).is_err());
    }
}

#[test]
fn a_saved_ticket_cannot_rebind_an_approval_or_enable_an_effect() {
    let mut a = fresh();
    let show = all(&mut a, json!(["show", "event_recovery"]));
    let q = &show[2]["example"];
    let t = a.request(q).unwrap();
    let host = all(&mut a, json!(["show", 1591]));
    assert_eq!(host[1]["read_only"], true);
    let api: Value = serde_json::from_str(include_str!("../../bridge/protocol.json")).unwrap();
    let spec = &api["matched"]["event_recovery"];
    assert_eq!(spec["compile"], show[1]["wire"]);
    assert_eq!(spec["window"], show[1]["window"]);
    assert_eq!(spec["join"], show[3]["join"]);
    assert!(api["argv"].as_array().unwrap().contains(&host[1]["argv"]));
    for (name, value) in host[1].as_object().unwrap() {
        assert_eq!(&spec[name], value)
    }
    assert_eq!(
        all(&mut a, json!(["show", 1592]))[1]["query"],
        json!(["work", "event_recovery"])
    );
    for change in [
        json!([64, 117, CAP, q[3], q[4]]),
        json!([64, 117, 0, "0".repeat(64), q[4]]),
        json!([64, 117, 0, q[3], [64, 117, [t]]]),
        json!([64, 117, 0, q[3], [64, 104, 0, 0]]),
    ] {
        assert!(a.request(&change).is_err())
    }
    for path in [
        "/0", "/1", "/2", "/3/0", "/3/1", "/3/2/0/0", "/3/2/0/1", "/3/2/0/2", "/3/2/0/3",
        "/3/2/0/4", "/4",
    ] {
        let mut tampered = t.clone();
        *tampered.pointer_mut(path).unwrap() = Value::Null;
        assert!(a.request(&json!([64, 117, [tampered]])).is_err());
    }
    assert!(Check::open(&t[3], &[0; 32]).is_err());
}

#[test]
fn a_thousand_windows_need_one_forward_scan_even_across_block_edges() {
    let mut a = fresh();
    let (first, delta) = event(&mut a, &[]);
    let mut log = Vec::new();
    let mut proof = Sha256::new();
    let mut entries = Vec::new();
    let request = &all(&mut a, json!(["show", "event_recovery"]))[2]["example"];
    for _ in 0..MAX {
        let mut q = request.clone();
        q[2] = json!(log.len());
        q[4][2] = json!(hex::encode(proof.clone().finalize()));
        entries.push(a.request(&q).unwrap());
        log.extend(&delta);
        proof.update(&delta);
    }
    assert_eq!(entries[0], first);
    let joined = a.request(&json!([64, 117, entries])).unwrap();
    assert!(a.request(&json!([64, 117, [joined, first]])).is_err());
    let check = open(&joined);
    let out = check
        .observe(&log[..], log.len() as u64, &hash(&log))
        .unwrap();
    assert_eq!(out[5], log.len());
    let states = out[2].as_array().unwrap();
    assert_eq!(states.len(), MAX);
    assert_eq!(states[MAX - 1], 1);
    assert!(states[..MAX - 1].iter().all(|s| s == 2));
    assert!(serde_json::to_vec(&out).unwrap().len() < 4096);
}
