use super::{all, floor::reference, fresh};
use serde_json::json;
use wtn_zyme::{
    Agent,
    floor::{Engine, Trace},
};

#[path = "../original/trace.rs"]
pub(super) mod independent;

const TABLE: [[u64; 7]; 4] = [
    [2, 1, 101, 201, 0, 100, 200],
    [3, 2, 102, 202, 1, 101, 201],
    [3, 2, 103, 203, 1, 101, 201],
    [4, 3, 104, 204, 2, 102, 202],
];

#[test]
fn replay_matches_wtn_through_loss_and_competing_writes() {
    let points = json!(TABLE);
    let mut covered = [0; 3];
    for first in 0..=4 {
        for mut k in 0..20usize.pow(3) {
            let mut events = [[0u64; 3]; 5];
            for r in &mut events[1..4] {
                let op = k % 5;
                *r = [
                    [0, 1, 2, 0, 2][op],
                    1 + (k / 5 % 4) as u64,
                    u64::from(op >= 3),
                ];
                k /= 20;
            }
            events[0] = [1, events[1][1], 0];
            events[4] = [1, events[3][1], 0];
            let trace = Trace::parse(&json!(first), &points, &json!(events)).unwrap();
            let answer = independent::execute(&trace);
            assert_eq!(trace.program().replay(first), answer, "{first} {events:?}");
            covered[match answer {
                Ok((_, Some(_), None)) => 0,
                Ok((_, None, Some(_))) => 1,
                Err((27, _)) => 2,
                _ => unreachable!(),
            }] += 1;
            for path in [Engine::Lowered, Engine::Folded, Engine::Consecutive] {
                assert_eq!(trace.replay(path), answer, "{path:?} {first} {events:?}");
            }
        }
    }
    assert!(covered.into_iter().all(|n| n > 0));
}

#[test]
fn reusable_program_preserves_every_prefix_and_every_lost_ack_boundary() {
    let table = json!(
        (1u64..=64)
            .map(|i| [i + 1, i, i + 100, i + 200, i - 1, i + 99, i + 199])
            .collect::<Vec<_>>()
    );
    let mut steps: Vec<_> = (1u64..=64)
        .map(|id| [if id == 1 { 0 } else { 2 }, id, 0])
        .collect();
    for at in 0..=64 {
        if at < 64 {
            steps[at][2] = 1;
        }
        let events = json!(steps);
        let p = Trace::parse(&json!(0), &table, &events).unwrap().program();
        assert_eq!(p.replay(65), Err((27, 0)));
        for first in 0..=64 {
            let reference = Trace::parse(&json!(first), &table, &events).unwrap();
            assert_eq!(
                p.replay(first),
                independent::execute(&reference),
                "{first} {at}"
            );
        }
        if at < 64 {
            steps[at][2] = 0;
        }
    }
}

#[test]
fn guard_checks_both_links_and_successor_even_at_overflow() {
    let events = json!([[2, 2, 0], [1, 2, 0], [2, 3, 0], [2, 4, 0]]);
    for (row, col, value) in [
        (0, 0, u64::MAX),
        (0, 1, u64::MAX),
        (1, 1, 0),
        (1, 0, 4),
        (1, 1, 3),
        (1, 4, 0),
        (1, 4, 3),
        (1, 5, 102),
        (1, 6, 204),
    ] {
        let mut t = TABLE;
        t[row][col] = value;
        let trace = Trace::parse(&json!(1), &json!(t), &events).unwrap();
        let got = trace.program().replay(1);
        assert_eq!(got, independent::execute(&trace));
        assert_eq!(&got.unwrap().0[..2], b"43");
    }
}

#[test]
fn compare_two_starts_has_bounded_output_and_never_retries() {
    let mut agent = fresh();
    let mut steps = vec![[1, 2, 0]; 64];
    steps[62] = [2, 2, 0];
    steps[63] = [2, 4, 1];
    let args = json!([[1, 2], TABLE, steps]);
    let page = agent.tool(
        &json!({"call":"task","args":["run","pq_floor_trace",args],"tokens":512,"remaining":2048}),
    );
    assert!(
        page.to_string().len() <= 512 && page.get("next").is_none(),
        "{page}"
    );
    let r = &page["data"][0]["preview"];
    assert_eq!(r["first_code"], 0);
    assert_eq!(r["unknown"], json!([[63, 2, 4], [63, 2, 4]]));
    assert_eq!(r["stored"], json!([null, null]));
    assert_eq!(
        r["codes"],
        json!([
            format!("{}7?", "3".repeat(62)),
            format!("{}4?", "6".repeat(62))
        ])
    );
    assert_eq!(r["retry"], false);
    assert_eq!(page["data"][0]["dispatch"], false);
    for (starts, step) in [
        (json!([1, 5]), [1, 2, 0]),
        (json!([1, 2, 3]), [1, 2, 0]),
        (json!([0, 1]), [0, 1, 1]),
        (json!([1, 0]), [0, 1, 1]),
    ] {
        assert_eq!(
            Agent::preview_task(&json!("pq_floor_trace"), &json!([starts, TABLE, [step]])),
            Err((27, 0))
        );
    }
}

#[test]
fn cached_read_is_local_to_the_retained_point_and_breaks_on_a_write() {
    let mut steps = vec![[1, 2, 0]; 64];
    steps[15] = [0, 1, 0];
    steps[31] = [2, 2, 0];
    steps[47] = [2, 3, 0];
    steps[60] = [2, 4, 1];
    let expected = format!(
        "{}5{}7{}4{}?",
        "1".repeat(15),
        "3".repeat(15),
        "6".repeat(15),
        "6".repeat(12)
    );
    let args = json!([0, TABLE, steps]);
    let trace = Trace::parse(&args[0], &args[1], &args[2]).unwrap();
    let page = Agent::preview_task(&json!("pq_floor_trace"), &args).unwrap();
    let r = &page[0]["preview"];
    assert_eq!(r["codes"], expected);
    assert_eq!(r["unknown"], json!([60, 2, 4]));
    assert!(r["stored"].is_null());
    assert_eq!(trace.view(Engine::Consecutive).unwrap(), *r);
    for (init, at) in [(0, 1), (1, 0)] {
        let bad = json!([init, TABLE, [[0, 1, 1], [1, 2, 1]]]);
        assert_eq!(
            Agent::preview_task(&json!("pq_floor_trace"), &bad),
            Err((27, at))
        );
    }
}

#[test]
fn ordered_proof_has_a_bounded_non_dispatching_route() {
    let mut a = fresh();
    let guard = json!([
        "guard",
        "checkpoint.floor_trace",
        "measured_by",
        "checkpoint.trace_cost",
        "checkpoint.trace_cost",
        "uses",
        "proof.blood",
        "checkpoint.floor_trace",
        "checked_by",
        "proof/floortrace/Serial.lean",
        "checkpoint.trace_cost",
        "checked_by",
        "tests/original/trace.rs",
        "checkpoint.floor_trace",
        "checked_by",
        "proof/floortrace/Program.lean",
        "checkpoint.floor_trace",
        "checked_by",
        "src/floor/program.rs"
    ]);
    assert_eq!(all(&mut a, guard), [json!([1, 6])]);
    let page = a.tool(
        &json!({"call":"task","args":["run","pq_floor_ir",[3]],"tokens":512,"remaining":2048}),
    );
    assert!(
        page.to_string().len() <= 512 && page.get("next").is_none(),
        "{page}"
    );
    assert_eq!(page["data"][0]["dispatch"], false);
    assert_eq!(page["data"][0]["preview"]["authority"], json!([]));
    assert_eq!(
        page["data"][0]["preview"]["argv"],
        json!(["sh", "ci/blood/check.sh", "ordered"])
    );
}
