use super::{all, checkpoint::original, fresh};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use wtn_zyme::{Agent, compile, floor};

#[path = "../original/floor.rs"]
pub(super) mod reference;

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
                            assert_eq!(wtn_zyme::checkpoint::folded::compare(&row), expected);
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
            assert_eq!(wtn_zyme::checkpoint::folded::compare(&row), 0);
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

const TABLE: [[u64; 7]; 4] = [
    [2, 1, 4, 5, 0, 1, 2],
    [3, 2, 6, 7, 1, 4, 5],
    [3, 2, 8, 9, 1, 4, 5],
    [4, 3, 10, 11, 2, 6, 7],
];

fn replay(initial: u64, events: &[[u64; 3]]) -> Value {
    let args = json!([initial, TABLE, events]);
    let page = Agent::preview_task(&json!("pq_floor_trace"), &args).unwrap();
    assert_eq!(page[0]["authority"], "none");
    assert_eq!(page[0]["dispatch"], false);
    page[0]["preview"].clone()
}

fn simulate(mut old: u64, events: &[[u64; 3]]) -> Value {
    let mut codes = String::new();
    for &[op, id, _] in events {
        let [h, r, state, head, ..] = if old == 0 {
            [0; 7]
        } else {
            TABLE[old as usize - 1]
        };
        let [height, release, _, _, checkpoint, prior, parent] = TABLE[id as usize - 1];
        let code = reference::status([
            op,
            u64::from(old != 0),
            u64::from(old == id),
            u64::from(old == checkpoint),
            u64::from(prior == state),
            u64::from(parent == head),
            h,
            r,
            height,
            release,
        ]);
        if code == 5 || code == 7 {
            old = id;
        }
        codes.push(char::from(b'0' + code as u8));
    }
    json!({"scope":"synthetic","codes":codes,"stored":old,"unknown":null,
        "current":null,"retry":false,"verified":false})
}

#[test]
fn ordered_floor_matches_the_locked_wtn_rule_for_every_three_event_history() {
    for initial in 0..=TABLE.len() as u64 {
        for mut index in 0..12u64.pow(3) {
            let mut steps = [[0; 3]; 3];
            for step in &mut steps {
                *step = [index % 3, 1 + index / 3 % 4, 0];
                index /= 12;
            }
            assert_eq!(
                replay(initial, &steps),
                simulate(initial, &steps),
                "{initial} {steps:?}"
            );
        }
    }
}

#[test]
fn competing_advances_update_the_read_view_once_in_lock_order() {
    for (a, b) in [(2, 3), (3, 2)] {
        let r = replay(
            0,
            &[
                [0, 1, 0],
                [2, a, 0],
                [2, b, 0],
                [1, b, 0],
                [2, a, 0],
                [1, a, 0],
                [2, 4, 0],
            ],
        );
        assert_eq!(r["codes"], if a == 2 { "5743467" } else { "5743464" });
        assert_eq!(r["stored"], if a == 2 { 4 } else { 3 });
    }
    let mut table = TABLE;
    for (field, bad) in [(0, 4), (1, 1), (4, 3), (5, 6), (6, 2)] {
        table[1][field] = bad;
        let args = json!([1, table, [[2, 2, 0], [1, 1, 0]]]);
        let page = Agent::preview_task(&json!("pq_floor_trace"), &args).unwrap();
        assert_eq!(page[0]["preview"]["codes"], "46");
        table = TABLE;
    }
    let mut fork = TABLE;
    fork[2] = fork[1];
    let args = json!([2, fork, [[1, 3, 0], [1, 2, 0]]]);
    let page = Agent::preview_task(&json!("pq_floor_trace"), &args).unwrap();
    assert_eq!(page[0]["preview"]["codes"], "36");
}

#[test]
fn missing_ack_stops_before_a_retry_and_requires_a_separate_read() {
    for (initial, op, id) in [(0, 0, 1), (1, 2, 2)] {
        let event = [op, id, 1];
        let intent = replay(initial, &[event]);
        assert_eq!(
            intent,
            json!({"scope":"synthetic","codes":"?","stored":null,
            "unknown":[0,initial,id],"verified":false,"retry":false,"current":null})
        );
        assert_eq!(
            intent,
            replay(initial, &[event, [op, id, 0], [1, id, 0], [2, 3, 0]])
        );
        assert_eq!(replay(id, &[[1, id, 0]])["codes"], "6");
        assert_eq!(
            replay(initial, &[[1, id, 0]])["codes"],
            if initial == 0 { "1" } else { "3" }
        );
    }
    let row = replay(0, &[[0, 1, 0], [1, 1, 0], [2, 2, 1], [2, 4, 0]]);
    assert_eq!(row["codes"], "56?");
    assert_eq!(row["unknown"], json!([2, 1, 2]));
}

#[test]
fn trace_program_decides_each_valid_slot_and_never_recovers_a_lost_ack_from_an_intent() {
    let desc = Agent::preview_task(&json!("pq_floor_ir"), &json!([2])).unwrap();
    let pipe = &desc[0]["preview"]["compose"];
    assert_eq!(pipe[0], json!(["pq_floor_ir", 1]));
    assert_eq!(pipe[1][3], 65);
    let bytes: Vec<u8> = serde_json::from_value(pipe[1][1].clone()).unwrap();
    let p = compile(&bytes).unwrap();
    assert_eq!((p.arity(), p.effects(), p.reads().len()), (4, 0, 0));
    let mut kernel = p.kernel().unwrap();
    for code in 0..=7 {
        for old in 0..=65 {
            for target in 1..=64 {
                for lost in 0..=1 {
                    let want = if lost != 0 || old == 65 {
                        65
                    } else if code == 5 || code == 7 {
                        target
                    } else {
                        old
                    };
                    assert_eq!(kernel.apply(&[code, old, target, lost]).unwrap(), [want]);
                }
            }
        }
    }
}

#[test]
fn trace_is_bounded_exact_and_available_to_both_agent_routes() {
    let mut a = fresh();
    let name = json!("pq_floor_trace");
    let hit = all(&mut a, json!(["show", "wtn-zyme#checkpoint.floor_trace"]));
    assert_eq!(hit[1]["args"][1], name);
    let table: Vec<_> = (1..=64)
        .map(|i| [i + 1, i, i + 1, i + 1, i - 1, i, i])
        .collect();
    let steps: Vec<_> = (1..=64)
        .map(|i| [if i == 1 { 0 } else { 2 }, i, 0])
        .collect();
    let args = json!([0, table, steps]);
    let wire = a.request(&json!([71, [[name, args]]])).unwrap();
    let page =
        a.tool(&json!({"call":"task","args":["run",name,args],"tokens":384,"remaining":4096}));
    assert_eq!(page["data"], wire[2][0]);
    let preview = &page["data"][0]["preview"];
    assert_eq!(preview["stored"], 64);
    assert_eq!(preview["codes"], format!("5{}", "7".repeat(63)));
    assert!(!page["data"].is_null() && page.get("next").is_none());
    assert!(serde_json::to_vec(&page).unwrap().len() <= 384);
    let bad = |v: Value| assert!(Agent::preview_task(&name, &v).is_err(), "{v}");
    for v in [
        json!([0, [], [[0, 1, 0]]]),
        json!([1, TABLE, []]),
        json!([5, TABLE, [[0, 1, 0]]]),
        json!([0, TABLE, [[2, 0, 0]]]),
        json!([0, TABLE, [[0, 1, 1], [1, 5, 0]]]),
        json!([0, TABLE, [[0, 1, 1], [0, 1, true]]]),
        json!([0, TABLE, [[0, 1, 1], [1, 1, 1]]]),
        json!([1, TABLE, [[0, 1, 1]]]),
        json!([0, TABLE, [[2, 1, 1]]]),
        json!([0, TABLE, [[0, 1, 2]]]),
        json!([0, TABLE, [[3, 1, 0]]]),
        json!([0, TABLE, [[1, 1]]]),
        json!([0, TABLE, vec![[1, 1, 0]; 65]]),
        json!([0, vec![TABLE[0]; 65], [[1, 1, 0]]]),
    ] {
        bad(v)
    }
    for (key, x) in [
        (0, 1),
        (2, 0),
        (2, 6),
        (3, 0),
        (4, 1),
        (4, 5),
        (5, 0),
        (6, 5),
    ] {
        let mut v = json!([1, TABLE, [[1, 1, 0]]]);
        v[1][0][key] = json!(x);
        bad(v);
    }
}
