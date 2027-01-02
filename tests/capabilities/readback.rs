use super::{all, fresh};
use serde_json::json;
use wtn_zyme::readback::{
    Op::{self, *},
    Session, parse, render,
};

#[path = "../original/readback.rs"]
mod original;
use original::{Masks, Memo, Original, Scan};

fn compare(ops: &[Op]) -> String {
    let mut session = Session::default();
    let mut reference = Original::<Scan>::new();
    let mut memo = Original::<Memo>::new();
    let mut indexed = Original::<Masks>::new();
    let mut codes = String::new();
    for (i, &op) in ops.iter().enumerate() {
        let expect = reference.step(op);
        for reply in [session.step(op), memo.step(op), indexed.step(op)] {
            assert_eq!(reply, expect, "{i} {ops:?}");
        }
        codes.push(char::from(expect.code));
    }
    codes
}

#[test]
fn duplicate_fix_is_stable_but_mutation_or_new_review_expires_coverage() {
    assert_eq!(
        compare(&[
            Read(0),
            Fix(11, 0),
            Mark(0, 11),
            Read(0),
            Fix(11, 0),
            Read(0),
            Dispute(21, 11),
            Read(0),
            Dispute(22, 11),
            Mark(0, 11),
            Read(0),
            Resolve(31, 11, 21, 1),
            Reopen(1),
            Read(0),
            Mark(1, 11),
            Read(1),
            Resolve(31, 11, 21, 2),
            Confirm(2),
            Read(1),
            Resolve(31, 11, 21, 3),
            Mark(0, 11),
            Read(0),
            Resolve(31, 11, 21, 3),
            Resolve(32, 11, 21, 3),
            Read(0),
            Retest(40, 11),
            Read(0),
            Fix(12, 11),
            Mark(1, 12),
            Read(1),
            Mark(0, 11),
            Read(0),
            Resolve(32, 12, 22, 3),
            Resolve(32, 11, 22, 3),
            Read(0),
            Read(1),
            Mark(0, 11),
            Read(0),
            Read(0),
            Reopen(3),
            Confirm(4),
            Resolve(31, 11, 21, 5),
            Fix(11, 0),
            Mark(0, 11),
            Read(0),
            Mark(0, 22),
            Read(0)
        ]),
        "?+@n=n+?+@oxv?@oxv?+@o=xo+?+@n@ox+??@rrvvx=@rx?"
    );
}

#[test]
fn all_short_suffixes_keep_every_intermediate_answer() {
    let alphabet = [
        Fix(1, 0),
        Fix(0, 0),
        Fix(3, 1),
        Dispute(2, 1),
        Dispute(4, 3),
        Retest(4, 1),
        Resolve(5, 1, 2, 3),
        Reopen(1),
        Confirm(2),
        Reopen(3),
        Mark(0, 1),
        Mark(0, 3),
        Mark(1, 2),
        Read(0),
        Read(1),
        Dispute(4, 0),
    ];
    let mut ops = [
        Fix(1, 0),
        Dispute(2, 1),
        Mark(0, 1),
        Read(0),
        Reopen(1),
        Confirm(2),
        Mark(1, 1),
        Read(1),
        Read(1),
        Read(1),
        Read(1),
        Read(0),
        Read(1),
    ];
    for mut n in 0..alphabet.len().pow(3) {
        for op in &mut ops[8..11] {
            *op = alphabet[n % alphabet.len()];
            n /= alphabet.len();
        }
        compare(&ops);
    }
}

#[test]
fn bit63_and_capacity_preserve_exact_wtn_replies() {
    let mut ops = vec![Fix(1, 0)];
    ops.extend((2..64).map(|i| Retest(i, 1)));
    ops.extend([
        Dispute(u64::MAX, 1),
        Mark(63, 1),
        Read(63),
        Dispute(65, 1),
        Read(63),
        Dispute(u64::MAX, 1),
        Read(63),
        Reopen(1),
        Confirm(2),
        Resolve(65, 1, u64::MAX, 3),
        Mark(63, 1),
        Read(63),
        Mark(64, 1),
        Read(64),
    ]);
    assert_eq!(compare(&ops), "+".repeat(64) + "@oxo=ovvx@ox?");
}

#[test]
fn malformed_wire_has_no_partial_run() {
    for input in [
        json!([]),
        json!([[]]),
        json!([[0, 1, 0], [7, 64]]),
        json!([[6, 64, 0]]),
        json!([[3, 1, 1, 1]]),
        json!([[7, -1]]),
        json!([[7, 0.0]]),
        json!([[4, 1, 0]]),
        json!([[5, null]]),
        json!([[8]]),
        json!(vec![[7, 0]; 257]),
    ] {
        assert!(parse(&input).is_err());
    }
    assert!(render(&[]).is_err());
    assert_eq!(
        parse(&json!([[0, u64::MAX, 0]])).unwrap(),
        [Fix(u64::MAX, 0)]
    );
}

#[test]
fn bounded_read_only_projection_and_its_proof_are_discoverable() {
    let mut a = fresh();
    let key = "reward.receipt_log";
    assert_eq!(
        all(
            &mut a,
            json!([
                "guard",
                key,
                "uses",
                "reward.review_revision",
                key,
                "checked_by",
                "proof/readback/Status.lean",
                key,
                "measured_by",
                "reward.receipt_cost",
                key,
                "excludes",
                "retry_uncertain_write"
            ])
        ),
        [json!([1, 4])]
    );
    let rows = json!([
        [0, 1, 0],
        [6, 0, 1],
        [7, 0],
        [2, 2, 1],
        [7, 0],
        [6, 0, 1],
        [7, 0]
    ]);
    let mut full = vec![json!([0, u64::MAX, 0])];
    full.extend((1..64).map(|i| json!([1, i, 0])));
    full.extend((1..=190).map(|i| json!([5 - i % 2, i])));
    full.extend([json!([6, 63, u64::MAX]), json!([7, 63])]);
    for (task, args) in [
        ("receipt_ir", json!([1])),
        ("receipt_ir", json!([2])),
        ("receipt_ir", json!([3])),
        ("receipt_log", json!([rows])),
        ("receipt_log", json!([full])),
        ("receipt_log", json!([vec![[7, 0]; 256]])),
    ] {
        let page =
            a.tool(&json!({"call":"task","args":["run",task,args],"tokens":512,"remaining":2048}));
        assert!(
            page.to_string().len() <= 512 && page.get("next").is_none(),
            "{page}"
        );
        let r = &page["data"][0];
        assert_eq!(r["authority"], "none", "{page}");
        assert_eq!(r["dispatch"], false);
        if task == "receipt_log" {
            let p = &r["preview"];
            assert_eq!(p["balance_delta"], 0);
            assert_eq!(p["retry"], false);
            assert_eq!(p["verified"], false);
            assert!(p["current"].is_null());
            if args[0] == rows {
                assert_eq!(p["codes"], "+@n+?@o");
                assert_eq!(p["last"], json!([1, 1, 2]));
            } else if args[0] == json!(full) {
                assert_eq!(p["last"], json!([u64::MAX, 191, 64]));
            } else {
                assert_eq!(p["codes"], "?".repeat(256));
            }
        }
    }
}
