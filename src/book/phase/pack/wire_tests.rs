use super::*;
use crate::{
    Agent,
    book::phase::{Plan, seal},
};
use serde_json::{Value, json};

fn both(a: &mut Agent, q: &[u8], path: bool) -> Value {
    let typed = wire(q);
    assert_eq!(
        typed.is_some(),
        path,
        "{}",
        String::from_utf8_lossy(&q[..q.len().min(108)])
    );
    let old =
        serde_json::to_vec(&a.respond(serde_json::from_slice(q).map_err(|_| (13, 0)))).unwrap();
    let new = serde_json::to_vec(&a.respond_json(q)).unwrap();
    assert_eq!(new, old);
    if let Some(v) = typed {
        assert_eq!(serde_json::to_vec(&v).unwrap(), old)
    }
    serde_json::from_slice(&new).unwrap()
}

#[test]
fn streamed_runs_have_the_same_order_mask_limits_and_reusable_selector() {
    let mut a = Agent::open(None).unwrap();
    for i in 1..=6 {
        for mut n in 0..3usize.pow(i) {
            let ids = (0..i)
                .map(|_| {
                    let x = [0, 1, 65535][n % 3];
                    n /= 3;
                    x
                })
                .collect::<Vec<u16>>();
            let mask = (i as usize + ids[0] as usize) % 7 + 1;
            let mut ask = |v| both(&mut a, &serde_json::to_vec(&v).unwrap(), true);
            let stop = ask(json!([64, 123, ids, 0]));
            assert!(stop[4].is_null());
            let residual = ask(json!([64, 123, ids, stop[3]]))[4].clone();
            let pin = "ef".repeat(32);
            let layout = ask(json!([64, 115, pin, mask, [123, ids]]));
            let compiled = ask(json!([64, 112, pin, mask, [123, ids], 10310]));
            assert_eq!(compiled[4], layout[2]);
            let prior = a
                .request(&json!([64, 112, pin, mask, residual, 10310]))
                .unwrap();
            assert_eq!(compiled, prior);
            let bytes = hex::decode(compiled[5].as_str().unwrap()).unwrap();
            let tag = seal(&bytes);
            let opened = Plan::open(&bytes, &tag).unwrap();
            assert_eq!(
                opened
                    .segments()
                    .flat_map(|(x, k)| std::iter::repeat_n(x, k))
                    .collect::<Vec<_>>(),
                ids
            );
            let other = a
                .request(&json!([64, 112, "ae".repeat(32), mask, residual, 10310]))
                .unwrap();
            assert_ne!(other[4], compiled[4]);
            assert!(Plan::open(&hex::decode(other[5].as_str().unwrap()).unwrap(), &tag).is_err());
        }
    }
}

#[test]
fn all_input_must_match_before_the_compiler_selects_the_stream() {
    let pin = "3a".repeat(32);
    let mut a = Agent::open(None).unwrap();
    let good = format!("[64,112,\"{pin}\",7,[123,[0,33,65535,65535]],4096]");
    for i in 0..good.len() {
        both(&mut a, &good.as_bytes()[..i], false);
    }
    both(&mut a, format!("{good}\r\n").as_bytes(), true);
    for bad in [
        "",
        "-0",
        "-1",
        "1.0",
        "1e1",
        "65536",
        "0001",
        "1,",
        "null",
        "{}",
        "true",
        "[0,0,1,2]",
        "[2,1,1,3]",
        "\"9\"",
        "1][",
        "0,null",
        "18446744073709551616",
    ] {
        both(&mut a, format!("[64,123,[{bad}],500]").as_bytes(), false);
        both(
            &mut a,
            good.replace("0,33,65535,65535", bad).as_bytes(),
            false,
        );
    }
    for bad in [
        format!("{good}[]"),
        format!("{good}\0"),
        good.replace(&pin, &pin.to_uppercase()),
        good.replace(",7,", ",0,"),
        good.replace(",7,", ",8,"),
        good.replace("[123,", "[122,"),
        good.replace(",4096]", ",4096,0]"),
        good.replace(",4096]", ",-1]"),
        good.replace(",4096]", ",4096.0]"),
    ] {
        both(&mut a, bad.as_bytes(), false);
    }
}

#[test]
fn residual_wire_requires_every_row_and_retains_explicit_frame_bytes() {
    let mut a = Agent::open(None).unwrap();
    let pin = "ff".repeat(32);
    for (raw, path) in [
        (json!([[0, 1, 3, 2], [2, 1, 3, 2]]), true),
        (json!([[65535, -65535, 2, 4]]), true),
        (json!(vec![[42, 0, 1, 64]; 512]), true),
        (json!(vec![[42, 0, 1, 1]; 513]), false),
        (json!([[65535, 1, 2, 4]]), false),
        (json!([[65535, -1, 0, 1]]), false),
        (json!([[2, 0, 1, 0]]), false),
        (json!([[0, 0, 1, 32768], [0, 0, 1, 1]]), false),
        (json!([[0, 0, 1, 1, null]]), false),
        (json!([[1, 0, 1, 3], 2]), false),
    ] {
        for cap in [0, 89, 90, 10310] {
            let q = serde_json::to_vec(&json!([64, 112, pin, 4, raw, cap])).unwrap();
            both(&mut a, &q, path);
            both(&mut a, &q[..q.len() - 1], false);
        }
    }
}
#[test]
fn spill_is_exact_and_never_truncates_or_assumes_a_grant() {
    let mut a = Agent::open(None).unwrap();
    for (n, step, path) in [
        (32768, 0, true),
        (32769, 0, false),
        (1024, 1, true),
        (1025, 1, false),
    ] {
        let ids = (0..n).map(|i| (i * step) % 2).collect::<Vec<_>>();
        for cap in [0, 89, 90, 10309, 10310] {
            let v = json!([64, 112, "0".repeat(64), 7, [123, ids], cap]);
            let out = both(&mut a, &serde_json::to_vec(&v).unwrap(), path);
            if path {
                assert_eq!(out[2][1], n);
                assert_eq!(out[5].is_string(), 2 * out[3].as_u64().unwrap() <= cap);
                assert_eq!(out[6], false);
            } else {
                assert_eq!(out[0], -1);
            }
        }
    }
}
