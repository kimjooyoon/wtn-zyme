use super::discovery_admission::original::Original;
use serde_json::{Value, json};
use wtn_zyme::{Agent, Discovery};

const ONE: [u64; 7] = [1, 2, 3, 4, 7, 7, 31];
const BUDGET: [u64; 5] = [5, 106, 106, 1, 106];

fn call(a: &mut Agent, args: Value, budget: u64) -> Value {
    a.request(&json!([63, ["run", "discovery_order", args], budget]))
        .unwrap()
}

#[test]
fn earlier_results_consume_budget_and_operator_quota_only_once() {
    let agree = [8, 9, 6, 4, 7, 7, 31];
    let mut same = agree;
    same[0] = 1;
    let mut repost = agree;
    repost[1] = 2;
    let mut related = agree;
    related[2] = 3;
    let mut dispute = ONE;
    dispute[6] |= 64;
    let rows = [dispute, ONE, same, repost, related, agree, dispute];
    for (budget, base, codes, totals) in [
        (BUDGET, vec![], [0, 3, 1, 1, 2, 2, 0], [106, 6, 100]),
        (
            [5, 106, 212, 1, 212],
            vec![],
            [0, 3, 1, 1, 2, 3, 0],
            [212, 12, 200],
        ),
        (
            [5, 106, 212, 2, 212],
            vec![],
            [0, 3, 1, 1, 3, 1, 0],
            [212, 12, 200],
        ),
        (
            [5, 106, 212, 1, 211],
            vec![],
            [0, 3, 1, 1, 2, 2, 0],
            [106, 6, 100],
        ),
        (
            BUDGET,
            vec![[1, 2, 3, 0]],
            [0, 1, 1, 1, 2, 3, 0],
            [106, 6, 100],
        ),
    ] {
        let next = Discovery::order(&base, budget, &rows).unwrap();
        assert_eq!(Some(next), Original::order(&base, budget, &rows));
        assert_eq!(&next.0[..7], &codes);
        assert_eq!(next.1, totals);
        let [gross, fee, net] = totals;
        let order = json!([budget, base, rows]);
        let digits = codes.iter().map(u8::to_string).collect::<String>();
        let expected = json!(["synthetic", digits, gross, fee, net, false]);
        let mut agent = Agent::open(None).unwrap();
        let reply = call(&mut agent, order.clone(), 256);
        let tool=agent.tool(&json!({"call":"task","args":["run","discovery_order",order],"tokens":256,"remaining":1024}));
        assert_eq!(
            reply[1]["data"],
            json!([{"authority":"none","dispatch":false,"preview":expected}])
        );
        assert_eq!(reply[1]["data"], tool["data"]);
        assert!(reply[1].get("next").is_none());
        assert_eq!(call(&mut agent, order, 256)[1]["data"], tool["data"]);
    }
}

#[test]
fn every_prefix_matches_the_pinned_original_and_its_compiled_kernel() {
    assert!(super::discovery_admission::original::pinned());
    for n in 0..=64u64 {
        let history: Vec<_> = (1..=n)
            .map(|id| {
                [
                    id,
                    u64::MAX - id,
                    3 + id % 2,
                    if id % 3 == 0 { 0 } else { 100 },
                ]
            })
            .collect();
        let mut state = history.clone();
        let mut rows = Vec::new();
        let budget = [5, 106, (n + 15) * 100, 9, 6400];
        let mut amounts = [0; 3];
        for i in 1..=64u64 {
            let row = [
                i * 2,
                if i % 9 == 0 { u64::MAX - 1 } else { i },
                10 + (i % 7),
                4,
                i,
                i,
                if i % 8 == 0 { 95 } else { 31 },
            ];
            rows.push(row);
            let mut input = [0; 12];
            input[..7].copy_from_slice(&row);
            input[7..].copy_from_slice(&budget);
            let current = Discovery::prepare(&state).unwrap();
            let answer = current.check(input).unwrap();
            assert_eq!(
                answer,
                Discovery::interpreted(&state).unwrap()(input).unwrap()
            );
            let actual = Discovery::order(&history, budget, &rows).unwrap();
            assert_eq!(Some(actual), Original::order(&history, budget, &rows));
            assert_eq!(
                Discovery::order_indexed(&history, budget, &rows).unwrap(),
                actual
            );
            assert_eq!(actual.0[i as usize - 1], answer[0] as u8);
            if answer[0] == 3 {
                state.push([row[0], row[1], row[2], answer[1]]);
                for j in 0..3 {
                    amounts[j] += answer[j + 1];
                }
            }
            assert_eq!(actual.1, amounts);
            assert!(actual.0[rows.len()..].iter().all(|&v| v == 0));
        }
    }
}

#[test]
fn packed_columns_handle_holes_wrap_high_words_and_repeated_authors() {
    for n in 1..=64u64 {
        for step in [1, 2, 64, 1 << 32, 0x9e3779b97f4a7c15] {
            let history: Vec<_> = (0..n)
                .rev()
                .map(|i| {
                    let offset = i.wrapping_mul(step);
                    [
                        1 + offset,
                        u64::MAX - offset,
                        if step == 1 { 100 + i } else { 100 + i % 3 },
                        0,
                    ]
                })
                .collect();
            let original = Original::prepare(&history).unwrap();
            let table = Discovery::prepare(&history).unwrap();
            for i in 0..=65u64 {
                for k in [i, i.wrapping_mul(step), u64::MAX - i, (1 << 32) + i] {
                    for (at, x) in [(0, k.wrapping_add(1)), (1, u64::MAX - k), (2, 100 + k % 70)] {
                        let mut input = [999, 1000, 101, 4, 7, 7, 31, 5, 106, 106, 1 + i % 4, 106];
                        input[at] = x;
                        assert_eq!(
                            table.check(input).unwrap(),
                            original.check(input),
                            "{n} {step} {input:?}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn malformed_suffix_and_overflow_never_release_partial_words() {
    let mut a = Agent::open(None).unwrap();
    let mut bad = ONE;
    bad[6] = 128;
    let collision = [[1u64, 2, 3, 0], [1, 4, 5, 6]];
    let over = [[3u64, 4, 5, u64::MAX], [6, 7, 8, 1]];
    for args in [
        json!([BUDGET, [], []]),
        json!([BUDGET, [], vec![ONE; 65]]),
        json!([BUDGET, [], [ONE, bad]]),
        json!([BUDGET, collision, [ONE]]),
        json!([BUDGET, over, [ONE]]),
        json!([BUDGET, [], [ONE, ["raw"]]]),
        json!([BUDGET, [], [ONE], true]),
        json!([null, [], [ONE]]),
    ] {
        let page = call(&mut a, args, 512);
        assert!(
            page[1].get("fault").is_some() && page[1].get("data").is_none(),
            "{page}"
        );
    }
    let rows = vec![ONE; 64];
    let result = call(&mut a, json!([BUDGET, [], rows]), 256);
    let words = &result[1]["data"][0]["preview"];
    assert_eq!(
        *words,
        json!([
            "synthetic",
            format!("3{}", "1".repeat(63)),
            106,
            6,
            100,
            false
        ]),
        "{result}"
    );
    let many = (1..=64).map(|i| [i, i, 3, 4, i, i, 31]).collect::<Vec<_>>();
    let max = call(
        &mut a,
        json!([[5, 1_000_000_000u64, u64::MAX, 64, u64::MAX], [], many]),
        256,
    );
    assert_eq!(
        max[1]["data"][0]["preview"],
        json!([
            "synthetic",
            "3".repeat(64),
            64_000_000_000u64,
            3_200_000_000u64,
            60_800_000_000u64,
            false
        ]),
        "{max}"
    );
    for spent in [u64::MAX - 106, u64::MAX - 105, u64::MAX] {
        let base = [[11, 12, 42, spent]];
        let budget = [5, 106, u64::MAX, 1, u64::MAX];
        let result = Discovery::order(&base, budget, &rows).unwrap();
        assert_eq!(Some(result), Original::order(&base, budget, &rows));
        assert_eq!(result.1[2], if spent == u64::MAX - 106 { 100 } else { 0 });
    }
}

#[test]
fn buckets_never_replace_identity_or_count_a_repost() {
    let budget = [5, 106, u64::MAX, 32, u64::MAX];
    let id = |n: u64| n.wrapping_mul(0xf1de83e19937733d);
    for n in 0..=64 {
        let history = (1..=n)
            .map(|i| [id(i), id(i + 100), id(i % 2 + 300), 100])
            .collect::<Vec<_>>();
        let mut rows = Vec::new();
        for i in 1..=64 {
            let key = if i % 5 == 0 { 1 } else { n + i };
            let r = [
                id(key),
                id(i + 200),
                id(i % 2 + 300),
                4,
                i,
                i,
                if i % 7 == 0 { 95 } else { 31 },
            ];
            rows.push(r);
            let got = Discovery::order_indexed(&history, budget, &rows);
            assert_eq!(got, Discovery::order(&history, budget, &rows));
            assert_eq!(got.ok(), Original::order(&history, budget, &rows));
        }
    }
    let mut rows = [ONE; 64];
    rows[63] = [u64::MAX, u64::MAX, u64::MAX, 4, 1, 1, 31];
    assert_eq!(
        Discovery::order_indexed(&[], budget, &rows).unwrap().0[63],
        3
    );
    rows[63][6] = 128;
    for (h, r) in [
        (&[][..], &rows[..]),
        (&[[1, 2, 3, u64::MAX], [3, 4, 5, 1]][..], &[ONE][..]),
        (&[[1, 2, 3, 0], [3, 2, 5, 1]], &[ONE]),
        (&[[0, 2, 3, 0]], &[ONE]),
        (&[[1, 2, 3, 0]; 65], &[ONE]),
        (&[], &[]),
        (&[], &[ONE; 65]),
    ] {
        assert!(Discovery::order(h, budget, r).is_err());
        assert_eq!(
            Discovery::order_indexed(h, budget, r),
            Discovery::order(h, budget, r)
        );
    }
}
