#[rustfmt::skip]
#[path = "../original/checkpoint.rs"]
pub(super) mod original;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use wtn_zyme::{Agent, checkpoint, compile};

const M: u64 = u64::MAX;

#[test]
fn compiler_candidates_bind_to_proofs_and_costs() {
    let mut agent = super::fresh();
    for (name, path) in [
        ("checkpoint.advance", "proof/ledger/checkpoint.smt2"),
        ("checkpoint.observe", "src/equivalence/folded.rs"),
        ("checkpoint.floor", "src/checkpoint/folded.rs"),
        ("checkpoint.floor", "proof/ledger/floor.smt2"),
    ] {
        let query = json!([
            "guard",
            name,
            "measured_by",
            "checkpoint_costs",
            "checkpoint_costs",
            "uses",
            "checkpoint_folded",
            "checkpoint_folded",
            "checked_by",
            path
        ]);
        assert_eq!(super::all(&mut agent, query), [json!([1, 3])]);
    }
}

#[test]
fn queue_costs_lead_to_verified_review_inputs() {
    let mut agent = super::fresh();
    for contract in [
        "checkpoint_costs",
        "review_projection_costs",
        "discovery_projection_costs",
    ] {
        let path = json!([
            "guard",
            "queue",
            "measured_by",
            "ledger_ci_costs",
            "ledger_ci_costs",
            "uses",
            contract,
            contract,
            "checked_by",
            "bridge/sparse.toml"
        ]);
        assert_eq!(super::all(&mut agent, path), [json!([1, 3])]);
        for file in [
            "ci/review.sh",
            "source/src/advance/image/inputs.rs",
            "source/src/advance/image/inputs/tests.rs",
            "source/src/advance/award/choice/tests/stages.rs",
        ] {
            let guard = json!([
                "guard",
                contract,
                "requires",
                "compiler_inputs",
                "compiler_inputs",
                "checked_by",
                file
            ]);
            assert_eq!(super::all(&mut agent, guard), [json!([1, 2])]);
        }
    }
}

fn ask(task: &str, inputs: &Value) -> Value {
    let data = Agent::preview_task(&json!(task), inputs).unwrap();
    assert_eq!(data.as_array().unwrap().len(), 1);
    assert_eq!(data[0]["authority"], "none");
    assert_eq!(data[0]["dispatch"], false);
    let mut a = Agent::open(None).unwrap();
    let page =
        a.tool(&json!({"call":"task","args":["run",task,inputs],"tokens":2048,"remaining":4096}));
    assert_eq!(page["data"], data);
    assert!(page.get("next").is_none());
    data[0]["preview"].clone()
}

#[test]
fn checkpoint_source_and_both_executors_are_bound() {
    let spec = ask("pq_ir", &json!([1]));
    assert_eq!(spec, checkpoint::ir());
    assert_eq!(
        spec["wtn"][2],
        hex::encode(Sha256::digest(include_bytes!("../original/checkpoint.rs")))
    );
    assert_eq!(spec["authority"], json!([]));
    let program =
        |s: &str| compile(&serde_json::from_value::<Vec<u8>>(spec[s][0].clone()).unwrap()).unwrap();
    let counters = program("pq_advance");
    let timing = program("pq_window");
    let mut a = counters.kernel().unwrap();
    let mut b = timing.kernel().unwrap();
    let words = [
        0,
        1,
        2,
        3,
        298,
        299,
        300,
        301,
        302,
        M - 301,
        M - 300,
        M - 299,
        M - 2,
        M - 1,
        M,
    ];
    let mut counts = [0; 3];
    for h in words {
        for v in words {
            for i in words {
                for j in words {
                    let pair = [h, v, i, j];
                    let x = u64::from(original::successor(pair));
                    assert_eq!(a.apply(&pair).unwrap(), [x]);
                    assert_eq!(checkpoint::advance(&pair).unwrap(), x);
                    assert_eq!(checkpoint::folded::advance(&pair), x);
                    for t in words {
                        let row = [h, v, i, j, t];
                        let y = match original::window(row) {
                            Ok(()) => 1,
                            Err("pq_window") => 0,
                            Err("pq_clock") => 2,
                            _ => unreachable!(),
                        };
                        counts[y as usize] += 1;
                        assert_eq!(b.apply(&row).unwrap(), [y], "{row:?}");
                        assert_eq!(checkpoint::observe(&row).unwrap(), y);
                        assert_eq!(checkpoint::folded::observe(&row), y, "{row:?}");
                    }
                }
            }
        }
    }
    assert!(counts.iter().all(|n| *n > 0));
    assert_eq!(counts.iter().sum::<usize>(), words.len().pow(5));
}

#[test]
fn batches_keep_order_and_only_filter_arithmetic() {
    for (name, one, other, error) in [
        ("pq_advance", json!([1, 0, 2, 1]), json!([M, 3, 0, 4]), '0'),
        (
            "pq_window",
            json!([0, 0, 300, 299, 299]),
            json!([M - 299, M - 2, M, M - 1, 2]),
            '2',
        ),
    ] {
        for n in [1, 3, 31, 63, 64] {
            let rows: Vec<_> = (0..n)
                .map(|i| if i % 2 == 0 { &one } else { &other })
                .collect();
            let codes: String = (0..n)
                .map(|i| if i % 2 == 0 { '1' } else { error })
                .collect();
            assert_eq!(
                ask(name, &json!([rows])),
                json!({"codes":codes,"current":null,"verified":false,"retry":false})
            );
        }
        let mut bad = vec![one.clone(); 64];
        for value in [json!(null), json!(false), json!(-1), json!(1.0), json!("0")] {
            bad[63][0] = value;
            assert_eq!(
                Agent::preview_task(&json!(name), &json!([bad])).unwrap_err(),
                (27, 63)
            );
        }
        for args in [
            json!([]),
            json!([[]]),
            json!([[one], 1]),
            json!([[[]]]),
            json!([vec![&one; 65]]),
        ] {
            assert!(Agent::preview_task(&json!(name), &args).is_err());
        }
    }
}
