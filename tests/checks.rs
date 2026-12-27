use serde_json::{Value, json};
use wtn_zyme::Agent;

fn drive(a: &mut Agent, v: Value) -> Value {
    a.request(&v).unwrap()
}

#[test]
fn forecasts_require_the_same_graph_and_every_signed_change() {
    let mut a = Agent::open(None).unwrap();
    let id = |n| json!([n, 160, "a".repeat(64)]);
    let wall = id(504);
    let peak = id(505);
    let expected = json!([[wall, 100, 2, 30, 300], [peak, 100, 1, 20, 0]]);
    let row = |n, m| json!([62, 1, expected, [[peak, m], [wall, n]]]);
    assert_eq!(drive(&mut a, row(70, 120))[1], true);
    for (x, y, i, reason) in [
        (65, 118, 0, 2),
        (97, 118, 0, 1),
        (70, 1199, 1, 2),
        (95, 98, 1, 1),
    ] {
        let decision = drive(&mut a, row(x, y));
        assert_eq!(decision[1], false);
        assert_eq!(decision[3][i][1], reason);
    }
    let mut v = row(71, 119);
    v[3][0][0][2] = json!("b".repeat(64));
    let r = drive(&mut a, v);
    assert_eq!(r[1], false);
    assert_eq!(r[3][1][1], 3);
    assert_eq!(r[3][2][1], 4);
    assert!(a.request(&json!([62, 1, [], []])).is_err());
    assert!(
        a.request(&json!([62, 1, expected, [[wall, 80], [wall, 80]]]))
            .is_err()
    );
    assert!(
        a.request(&json!([62, 1, [[id(501), 0, 1, 2, 1]], []]))
            .is_err()
    );
    assert!(
        a.request(&json!([62, 1, [[id(9999), 0, 1, 2, 0]], []]))
            .is_err()
    );
    let m = u64::MAX;
    assert_eq!(
        drive(
            &mut a,
            json!([
                62,
                1,
                [[wall, m, 2, m, 300], [peak, 0, 1, m, 300]],
                [[wall, 0], [peak, m]]
            ])
        )[1],
        true
    );
}

#[test]
fn additions_removals_and_rewires_are_distinct() {
    let mut a = Agent::open(None).unwrap();
    let first = json!([[1, 2, 3]]);
    let next = json!([[1, 2, 4]]);
    assert_eq!(
        drive(&mut a, json!([62, 2, first, next])),
        json!([62, 3, first, next])
    );
    for (old, new, relation) in [
        (first.clone(), first.clone(), 0),
        (first.clone(), json!([]), 1),
        (json!([]), first, 2),
    ] {
        assert_eq!(drive(&mut a, json!([62, 2, old, new]))[1], relation);
    }
    assert_eq!(
        a.tool(&json!({"call":"checks","args":["metrics"]}))["n"],
        14
    );
    assert_eq!(
        a.tool(&json!({"call":"find","args":["phase_peak"]}))["data"][0][0],
        505
    );
}

#[test]
fn only_independent_tests_share_an_ordered_input() {
    let mut a = Agent::open(None).unwrap();
    let rev = "1".repeat(40);
    let x = "a".repeat(64);
    let y = "b".repeat(64);
    let t = json!([
        [1, 0, 2, rev, [x, y], [18, 21]],
        [2, 4, 2, rev, [x, y], [20, 21]],
        [3, 4, 2, rev, [y, x], [19]],
        [4, 4, 1, rev, [x, y], [2]]
    ]);
    let r = drive(&mut a, json!([62, 3, t]));
    assert_eq!(
        r[2],
        json!([2, rev, [x, y], [18, 20, 21], [[2, [20, 21]], [1, [18, 21]]]])
    );
    let mut changed = t.clone();
    changed[2][1] = json!(5);
    assert_eq!(drive(&mut a, json!([62, 3, changed]))[2][3], json!([19]));
    for targets in [json!([]), json!([21, 20]), json!([20, 20]), json!([22])] {
        assert!(
            a.request(&json!([62, 3, [[1, 0, 2, rev, [x], targets]]]))
                .is_err()
        )
    }
    let mut other = t.clone();
    other[1][3] = json!("c".repeat(40));
    assert_eq!(
        drive(&mut a, json!([62, 3, other]))[2][4],
        json!([[2, [20, 21]]])
    );
}

#[test]
fn pinned_purchase_confirmations_share_one_inspection_but_never_a_legacy_reference() {
    let mut a = Agent::open(None).unwrap();
    let rev = "1".repeat(40);
    let pins = json!(["c".repeat(64)]);
    let cases = json!([
        [1, 40, 3, rev, pins, [22]],
        [2, 30, 2, rev, pins, [21]],
        [3, 80, 3, rev, pins, [23]],
        [4, 80, 3, rev, pins, [22, 23]]
    ]);
    let r = drive(&mut a, json!([62, 3, cases]));
    let session = drive(&mut a, json!([62, 3, [[1, 40, 3, rev, pins, [24]]]]));
    assert_eq!(session[2][3], json!([24]));
    let batch = drive(
        &mut a,
        json!([
            62,
            3,
            [[1, 40, 3, rev, pins, [24]], [2, 50, 3, rev, pins, [25]]]
        ]),
    );
    assert_eq!(batch[2][3], json!([24, 25]));
    assert_eq!(batch[2][4], json!([[2, [25]], [1, [24]]]));
    assert_eq!(r[2][3], json!([22, 23]));
    assert_eq!(r[2][4], json!([[3, [23]], [4, [22, 23]], [1, [22]]]));
    for t in [json!([21]), json!([22, 26]), json!([23, 22])] {
        assert!(
            a.request(&json!([62, 3, [[1, 1, 3, rev, pins, t]]]))
                .is_err()
        );
    }
}

#[test]
fn host_priorities_reorder_waiters_and_prune_dead_owners() {
    use std::{
        fs,
        io::Write,
        os::unix::fs::DirBuilderExt,
        process::{Command, Stdio},
        time::Duration,
    };
    let path = std::env::temp_dir().join(format!("zyme-live-{}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
    let slot = fs::File::create(path.join("execution")).unwrap();
    slot.lock().unwrap();
    let cmd = || {
        let mut c = Command::new(env!("CARGO_BIN_EXE_wtn-zyme"));
        c.env("ZYME_QUEUE_ROOT", &path);
        c
    };
    let query = |v: Value| {
        let mut p = cmd()
            .arg("18")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        p.stdin
            .take()
            .unwrap()
            .write_all(&serde_json::to_vec(&v).unwrap())
            .unwrap();
        let output = p.wait_with_output().unwrap();
        assert!(output.status.success());
        serde_json::from_slice::<Value>(&output.stdout).unwrap()
    };
    let launch = |level: &str, count: usize| {
        let mut p = cmd()
            .args(["19", level, "rustc", "-V"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        for _ in 0..100 {
            if query(json!(["list"])).as_array().unwrap().len() == count {
                return p;
            }
            std::thread::sleep(Duration::from_millis(20))
        }
        let _ = p.kill();
        let _ = p.wait();
        panic!()
    };
    let mut low = launch("1", 1);
    let mut high = launch("90", 2);
    let mut dead = launch("255", 3);
    dead.kill().unwrap();
    dead.wait().unwrap();
    let req = query(json!(["priority", 1, 200]));
    assert_eq!(req[0][2][4], json!([[1, [0]]]));
    assert_eq!(query(json!(["history"]))[0][3], "abandoned");
    drop(slot);
    assert!(low.wait().unwrap().success());
    assert!(high.wait().unwrap().success());
    let log = query(json!(["history"]));
    assert_eq!(log[1][2][4][0][0], 1);
    assert_eq!(log[0][2][4][0][0], 2);
    fs::remove_dir_all(path).unwrap()
}

#[test]
fn relative_queries_keep_shared_programs_and_independent_costs_separate() {
    let mut a = Agent::open(None).unwrap();
    let alias = drive(&mut a, json!([62, 5, 23, 22]));
    assert_eq!(
        alias[1][0],
        json!(["policy_slots", 23, 22, "equal", 22, 22])
    );
    assert_eq!(alias[1][1][1], "reuses");
    assert_eq!(alias[1].as_array().unwrap().len(), 3);
    assert!(a.request(&json!([62, 5, 999, 22])).is_err());
    let page = a.tool(&json!({"call":"checks","args":["relative",22,21],"tokens":384,"take":5}));
    assert_eq!(page["data"][0][3], "incomparable");
    assert_eq!(page["data"][1], json!([500, "more", 21, 174, 22, 260]));
    assert_eq!(page["data"][3], json!([502, "less", 21, 8, 22, 2]));
    assert!(page["next"].is_object());
    let raw = drive(&mut a, json!([62, 4, 505]));
    assert!(raw[1].as_array().unwrap().len() >= 2);
    assert_ne!(raw[1][0][0][0][2], raw[1][1][0][0][2]);
    let labels = drive(&mut a, json!([62, 4, 51940488341u64, "edges"]));
    assert_eq!(labels[1][0][0], 20);
    assert_eq!(labels[1][1][0], 21);
    assert_ne!(labels[1][0][2], labels[1][1][2]);
    let decoder = drive(&mut a, json!([62, 4, 51942912686u64, "edges"]));
    assert_eq!(decoder[1].as_array().unwrap().len(), 23);
    for (case, expected) in [
        (20, json!([20, "refused", 1, null])),
        (21, json!([21, "refused", 1, null])),
        (22, json!([22, "refused", 2, 2])),
        (19, json!([19, "committed", 0, null])),
    ] {
        assert_eq!(
            *decoder[1]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row[0] == case)
                .unwrap(),
            expected
        );
    }
}

include!("checks/purchase.rs");
include!("checks/tasks.rs");
include!("checks/author.rs");
include!("checks/feedback.rs");
include!("checks/commit.rs");
include!("checks/claims.rs");
include!("checks/draft.rs");
include!("checks/selection.rs");
include!("checks/market.rs");
include!("checks/session.rs");
include!("checks/preference.rs");
include!("checks/supply.rs");
include!("checks/delivery.rs");
include!("checks/inputs.rs");
include!("checks/quotes.rs");
include!("checks/external.rs");
include!("checks/footprint.rs");
include!("checks/resale.rs");
include!("checks/reads.rs");
include!("checks/reward.rs");
