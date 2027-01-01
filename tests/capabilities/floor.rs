use super::{all, checkpoint::original, fresh};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use wtn_zyme::{Agent, compile, floor};

#[path = "../original/floor.rs"]
mod reference;

#[test]
fn locked_floor_compares_original_kernel_and_lowered_decisions() {
    let spec = floor::ir();
    for (key, bytes) in [
        (
            "wtn",
            include_bytes!("../original/floor_rule.rs").as_slice(),
        ),
        (
            "successor",
            include_bytes!("../original/checkpoint.rs").as_slice(),
        ),
    ] {
        assert_eq!(spec[key][2], hex::encode(Sha256::digest(bytes)));
    }
    let code = serde_json::from_value::<Vec<u8>>(spec["pq_floor"][0].clone()).unwrap();
    let program = compile(&code).unwrap();
    assert_eq!(
        (program.arity(), program.effects(), program.reads().len()),
        (10, 0, 0)
    );
    let mut kernel = program.kernel().unwrap();
    let mut counts = [0; 8];
    let words = [0, 1, 2, 3, u64::MAX - 1, u64::MAX];
    for op in [0, 1, 2, 3] {
        for mask in 0..32u64 {
            let [p, e, c, s, b] = [0, 1, 2, 3, 4].map(|n| (mask >> n) & 1u64);
            for h in words {
                for r in words {
                    for nh in words {
                        for nr in words {
                            let row = [op, p, e, c, s, b, h, r, nh, nr];
                            let expected = reference::status(row);
                            counts[expected as usize] += 1;
                            assert_eq!(kernel.apply(&row).unwrap(), [expected], "{row:?}");
                            assert_eq!(floor::compare(&row), Ok(expected), "{row:?}");
                        }
                    }
                }
            }
        }
    }
    assert!(counts.into_iter().all(|v| v != 0));
    for field in 0..6 {
        for n in [3, 1 << 32, (1 << 32) + 1, u64::MAX] {
            let mut row = [2, 1, 1, 1, 1, 1, 2, 0, 3, 1];
            row[field] = n;
            assert_eq!(reference::status(row), 0);
            assert_eq!(floor::compare(&row), Ok(0));
            assert_eq!(kernel.apply(&row).unwrap(), [0]);
        }
    }
}

#[test]
fn task_never_returns_a_write_or_authority() {
    let mut a = fresh();
    let hit = all(&mut a, json!(["show", "wtn-zyme#checkpoint.floor"]));
    assert_eq!(hit[1]["args"][1], "pq_floor");
    let ir = Agent::preview_task(&json!("pq_floor_ir"), &json!([1])).unwrap();
    assert_eq!(ir[0]["preview"], floor::ir());
    let args = json!([[
        [2, 1, 0, 1, 2, 1, 2, 0, 3, 1],
        [1, 0, 1, 0, 0, 0, 0, 0, 2, 0],
        [0, 1, 0, 0, 0, 0, 2, 0, 2, 0],
        [1, 1, 0, 1, 1, 1, 2, 0, 3, 1],
        [2, 1, 0, 1, 1, 1, 3, 1, 3, 1],
        [0, 0, 0, 0, 0, 0, 0, 0, 2, 0],
        [1, 1, 1, 0, 0, 0, 2, 0, 2, 0],
        [2, 1, 0, 1, 1, 1, 2, 0, 3, 1]
    ]]);
    let expected = json!([{"authority":"none","dispatch":false,
        "preview":{"codes":"01234567","current":null,"verified":false,"retry":false}}]);
    let page = a
        .tool(&json!({"call":"task","args":["run","pq_floor",args],"tokens":384,"remaining":4096}));
    assert_eq!(page["data"], expected, "{page}");
    let answer = a
        .request(&json!([71, [["pq_floor", args], ["pq_floor", args]]]))
        .unwrap();
    assert_eq!(answer, json!([71, 1, [expected, expected]]));
    let mut wrong = args.clone();
    wrong[0][6][1] = json!(true);
    assert_eq!(
        Agent::preview_task(&json!("pq_floor"), &wrong).unwrap_err(),
        (27, 6)
    );
    for bad in [
        Value::Null,
        json!([]),
        json!([[]]),
        json!([vec![args[0][0].clone(); 65]]),
        json!([[[0, 0]]]),
    ] {
        assert!(Agent::preview_task(&json!("pq_floor"), &bad).is_err());
    }
}
