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

#[test]
fn purchase_dag_rejects_compensating_regressions_while_preserving_target_evidence() {
    let mut a = Agent::open(None).unwrap();
    let source = drive(&mut a, json!([62, 7]));
    let built = drive(&mut a, source);
    assert_eq!(built[2], 8);
    assert_eq!(built[4], 0);
    let bytes: Vec<u8> = serde_json::from_value(built[1].clone()).unwrap();
    let plan = wtn_zyme::compile(&bytes).unwrap();
    let mut k = plan.kernel().unwrap();
    for row in [
        [100, 97, 100, 97, 2, 1, 7, 1],
        [100, 96, 100, 96, 100, 1, 100, 1],
        [1000, 1, 100, 101, 100, 1, 100, 1],
        [1000, 1, 1000, 1, 100, 1, 100, 1],
        [1000, 1, 1000, 1, 1, 2, 3, 4],
        [1000, 1, 1000, 1, 3, 2, 3, 4],
        [u64::MAX / 10000, 1, 1000, 1, 100, 1, 100, 1],
    ] {
        let mut expected = [0, 0];
        let mut safe = true;
        for (i, v) in row.as_chunks::<2>().0.iter().enumerate() {
            safe &= v[0] >= v[1];
            if v[0].saturating_sub(v[1]) * 100 > v[0] * (if i < 2 { 3 } else { 0 }) {
                expected[0] |= 1 << i;
            }
            if v[0] >= v[1] * (if i < 2 { 1000 } else { 100 }) {
                expected[1] |= 1 << i;
            }
        }
        if !safe {
            expected[0] = 0;
        }
        assert_eq!(k.apply(&row).unwrap(), expected);
    }
    assert!(k.apply(&[1, 0, 1, 1, 1, 1, 1, 1]).is_err());
    assert!(k.apply(&[u64::MAX, 1, 1, 1, 1, 1, 1, 1]).is_err());
}

#[test]
fn lowering_binds_the_authorized_request_and_only_returns_verified_read_frames() {
    use sha2::{Digest, Sha256};
    let mut a = Agent::open(None).unwrap();
    let open = include_bytes!("../fixtures/buyer-open-25.bin");
    let config: Value =
        serde_json::from_str(include_str!("../ecosystem/equivalence/current.json")).unwrap();
    let receipts: Value =
        serde_json::from_str(include_str!("../src/checks/confirmation.json")).unwrap();
    let found = a.tool(&json!({"call":"find","args":["purchase_lowering"]}));
    assert_eq!(found["data"][0][0], 517);
    let input = hex::encode(open);
    assert_eq!(
        config["open"]["hex_sha256"],
        hex::encode(Sha256::digest(input.as_bytes()))
    );
    let row = &receipts
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["source"] == config["source"])
        .unwrap()["batch"][4][0];
    for (i, action) in [1, 0].into_iter().enumerate() {
        let receipt = &row[4]["metrics"][i];
        let grant = json!([row[2][2], 2, 16, action, receipt["pair"][0]]);
        for metric in 520..=523 {
            let detail = drive(&mut a, json!([62, 6, metric, 25, i]));
            let compiled = drive(&mut a, json!([62, 8, metric, grant, input]));
            let rows = &compiled[1];
            assert_eq!(rows[0], json!([detail[1][0][4], 25, i, metric, 16, action]));
            assert_eq!(rows[1], json!(["scope", detail[1][1][1], config["source"]]));
            if rows[0][0] == 25 {
                assert_eq!(
                    rows[2],
                    json!(["expect", receipt["size"][4], receipt["pair"][2]])
                );
                assert_eq!(rows[3][1], json!([3, 2, 3]));
                let frame = hex::decode(rows[3][2].as_str().unwrap()).unwrap();
                assert_eq!(frame.len(), 176);
                assert_eq!(hex::encode(Sha256::digest(frame)), receipt["pair"][1]);
            } else {
                assert_eq!(rows[2], json!(["retain", [62, 6, metric, 25, i]]));
                assert_eq!(rows.as_array().unwrap().len(), 3);
            }
        }
        let page=a.tool(&json!({"call":"checks","args":["lower",520,grant,input],"remaining":4096,"tokens":192,"take":1}));
        assert_eq!(page["data"][0][0], if action == 1 { 25 } else { 0 });
        assert!(page["next"].is_object());
        let mut wrong = grant.clone();
        wrong[0] = config["wtn"]["source"].clone();
        assert!(a.request(&json!([62, 8, 520, wrong, input])).is_err());
        for (idx, bad) in [
            (1, json!(3)),
            (2, json!(15)),
            (3, json!(1 - action)),
            (4, json!("0".repeat(64))),
        ] {
            let mut changed = grant.clone();
            changed[idx] = bad;
            assert!(a.request(&json!([62, 8, 520, changed, input])).is_err());
        }
        for pos in 0..open.len() {
            let mut changed = *open;
            changed[pos] ^= 1;
            assert!(
                a.request(&json!([62, 8, 520, grant, hex::encode(changed)]))
                    .is_err()
            );
        }
    }
}

#[test]
fn purchase_trials_reuse_exact_observations_and_stay_within_the_call_budget() {
    let mut a = Agent::open(None).unwrap();
    let choices = drive(&mut a, json!([62, 6]));
    assert_eq!(choices[1][0], json!([22, 0, 17, "mixed", 0, [520], 0]));
    assert_eq!(choices[1][2], json!([23, 0, 17, "mixed", 0, [520], 0]));
    let detail = drive(&mut a, json!([62, 6, 520, 23, 2]));
    assert_eq!(detail[1][0], json!([23, 2, 128, "done", 23, [], 12]));
    assert_eq!(detail[1][4], json!([522, [130, 1], true, true]));
    assert_eq!(drive(&mut a, json!([62, 6, 521, 23, 2]))[1][0][4], 0);
    for i in 0..2 {
        let session = drive(&mut a, json!([62, 6, 522, 24, i]));
        let single = drive(&mut a, json!([62, 6, 522, 25, i]));
        assert_ne!(session[1][1][1], single[1][1][1]);
        assert_eq!(session[1][1][2], single[1][1][2]);
        assert_eq!(single[1][4][1], json!([session[1][4][1][0], 1]));
        assert_eq!(
            single[1].as_array().unwrap().last().unwrap(),
            &json!([25, i, "same_work", 24, session[1][1][1], 16, 1])
        );
    }
    let observed = drive(&mut a, json!([62, 4, 520]));
    assert_eq!(observed[1][4][0][0][2], detail[1][1][1]);
    assert_eq!(observed[1][4][0][1], detail[1][2][1]);
    assert_eq!(observed[1][4][2], detail[1][1][3]);
    assert!(a.request(&json!([62, 6, 505])).is_err());
    assert!(a.request(&json!([62, 6, 520, 22, 2])).is_err());
    let found = a.tool(&json!({"call":"find","args":["purchase_selection"]}));
    assert_eq!(found["data"][0][0], 516);
    let page = a.tool(&json!({"call":"checks","args":["choose",520,23,2],"take":1,"tokens":180}));
    assert_eq!(page["data"][0], detail[1][0]);
    assert!(page["next"].is_object());
}

fn task(a: &mut Agent, args: Value) -> Value {
    a.tool(&json!({"call":"task","args":args,"tokens":4096,"remaining":32768,"take":64}))
}

#[test]
fn task_inputs_are_exact_and_reuse_links_to_the_original_call() {
    let mut a = Agent::open(None).unwrap();
    let run = json!(["run", "choice", [25, 1]]);
    let first = task(&mut a, run.clone());
    assert_eq!(first["data"][0][0], "verified", "{first}");
    let next = task(&mut a, run);
    assert_eq!(first["data"], next["data"]);
    assert_eq!(
        task(&mut a, json!(["recent"]))["data"][0],
        json!([2, "task", 2, 2, [1]])
    );
    assert_eq!(
        task(&mut a, json!(["links", 1]))["data"],
        json!([[2, "uses", 1]])
    );
    let spec = json!([1,1,[["digest",{"1":[0]}]],[{"0":[0]}]]);
    let prior = task(&mut a, json!(["run", spec, [1]]));
    let key = &prior["ref"];
    let args = json!([{"2":[1,0,2]}]);
    let good = json!([[0, [1, 0, 2]]]);
    for bad in [
        json!(["run", key, args]),
        json!(["scoped", key, args, []]),
        json!(["scoped", key, args, [[0, [1, 0]]]]),
        json!(["scoped", key, args, [[0, [1, 0, 3]]]]),
        json!(["scoped", key, [1], good]),
        json!(["scoped", key, args, [[0, [1, 0, 2]], [0, [1, 0, 2]]]]),
        json!(["run",[1,1,[["digest",{"0":[0]}]],[{"0":[0]}]],[0]]),
        json!(["run",[1,1,[["digest",0]],[{"0":[0]}]],[0]]),
        json!(["run",[1,0,[["digest",0],["digest",1]],[{"0":[0]}]],[]]),
        json!(["run",[1,0,[[3,"host"]],[{"0":[0]}]],[]]),
        json!(["run", "choice", [25, 55]]),
    ] {
        let result = task(&mut a, bad.clone());
        assert!(!result["fault"].is_null(), "{bad}: {result}");
    }
    let r = task(&mut a, json!(["scoped", key, args, good]));
    assert_eq!(r["data"], prior["data"], "{r}");
    let recent = task(&mut a, json!(["recent"]));
    assert_eq!(recent["n"], 4);
    assert_eq!(recent["data"][0][4], json!([1, key]));
    let edges = task(&mut a, json!(["edges", r["ref"]]));
    assert!(
        edges["data"]
            .as_array()
            .unwrap()
            .contains(&json!(["ref", 0, 1, 0, [2]]))
    );
    let mut other = Agent::open(None).unwrap();
    assert!(!task(&mut other, json!(["scoped", spec, args, good]))["fault"].is_null());
    for _ in 0..66 {
        assert_eq!(task(&mut a, json!(["run", spec, [1]]))["n"], 1);
    }
    assert_eq!(task(&mut a, json!(["recent"]))["n"], 64);
    assert!(!task(&mut a, json!(["edges", 1]))["fault"].is_null());
}

#[test]
fn agent_tasks_require_every_input_and_replay_the_real_operations() {
    let mut a = Agent::open(None).unwrap();
    let expected = json!([501, 160, "a".repeat(64)]);
    let pack = "a".repeat(64);
    let before = json!([pack,"b".repeat(40),{"x":[1],"y":0}]);
    let after = json!([pack,"c".repeat(40),{"x":[2],"y":0}]);
    let changes = json!([[["x", 0], 1, 2]]);
    let receipts: Value =
        serde_json::from_str(include_str!("../src/checks/confirmation.json")).unwrap();
    let row = &receipts
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["batch"][2][3] == json!([25]))
        .unwrap()["batch"][4][0];
    let grant = json!([row[2][2], 2, 16, 1, row[4]["metrics"][0]["pair"][0]]);
    let input = hex::encode(include_bytes!("../fixtures/buyer-open-25.bin"));
    let tickets = json!([[1, 1, 1, "a".repeat(40), [pack, pack], [1]]]);
    let tests = [
        ("buyer", json!([520, grant, input])),
        ("choice", json!([25, 0])),
        ("compare", json!([before, after, changes])),
        ("queue", json!([tickets])),
        (
            "forecast",
            json!([[[expected, 1, 0, 0, 0]], [[expected, 1]]]),
        ),
        ("relative", json!([23, 22])),
        ("action", json!([3])),
        ("ledger", json!([[], [[1]]])),
        ("cost", json!([[[1, 2, 3]], [[1, 3, 2]]])),
        ("receipt", json!([51944901472u64])),
    ];
    for (name, args) in tests {
        let needs = task(&mut a, json!(["needs", name]));
        assert_eq!(
            needs["n"],
            args.as_array().unwrap().len() + 1,
            "{name}: {needs}"
        );
        let value = task(&mut a, json!(["run", name, args]));
        assert!(value["n"].as_u64().unwrap_or(0) > 0, "{name}: {value}");
        if name == "buyer" {
            assert_eq!(value["data"][0][0], 25);
            assert_eq!(value["data"][3][1], json!([3, 2, 3]));
            assert_eq!(
                value["data"].as_array().unwrap().last().unwrap()[0],
                "verified"
            );
        }
    }
    let mut changed = after.clone();
    changed[2]["y"] = json!(1);
    for args in [
        json!([before, changed, changes]),
        json!([before, after, []]),
        json!([before, after, [changes[0], changes[0]]]),
    ] {
        assert!(!task(&mut a, json!(["run", "compare", args]))["fault"].is_null());
    }
}

#[test]
fn json_tool_requires_the_exact_program_and_read_set() {
    use sha2::{Digest, Sha256};
    use std::{fs, io::Write, process::Command, process::Stdio};
    let tmp = std::env::temp_dir().join(format!("zyme-author-{}", std::process::id()));
    fs::create_dir(&tmp).unwrap();
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _guard = Cleanup(tmp.clone());
    let git = Command::new("git")
        .args([
            "rev-parse",
            "--path-format=absolute",
            "--git-path",
            "objects",
        ])
        .output()
        .unwrap();
    assert!(git.status.success());
    assert!(
        Command::new("git")
            .current_dir(&tmp)
            .args(["init", "-q"])
            .status()
            .unwrap()
            .success()
    );
    fs::write(tmp.join(".git/objects/info/alternates"), git.stdout).unwrap();
    let cli = |args: &[&str], stdin: &[u8], ok: bool| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_wtn-zyme"))
            .current_dir(&tmp)
            .arg("20")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        if !stdin.is_empty() {
            child.stdin.take().unwrap().write_all(stdin).unwrap();
        }
        let result = child.wait_with_output().unwrap();
        assert_eq!(
            result.status.success(),
            ok,
            "{args:?} {:?}",
            String::from_utf8_lossy(&result.stderr)
        );
        serde_json::from_slice::<Value>(&result.stdout).unwrap_or(Value::Null)
    };
    let file = "sample.json";
    let target = tmp.join(file);
    let code = tmp.join("ci/inputs/sample.json.z");
    let initial = cli(&["set", file, "", "object"], &[], true);
    assert!(initial[2][0][2].is_null());
    cli(&["set", file, "/a~1b", "array"], &[], true);
    let pin = cli(
        &["set", file, "/a~1b/-", "u64", "18446744073709551615"],
        &[],
        true,
    );
    let out = fs::read(&target).unwrap();
    let program = fs::read(&code).unwrap();
    assert_eq!(pin[4], hex::encode(Sha256::digest(&out)));
    assert_eq!(pin[1], hex::encode(Sha256::digest(&program)));
    assert_eq!(cli(&["check", file], &[], true), pin);
    assert_eq!(
        cli(&["steps", file], &[], true),
        json!([["set",[],{"a/b":[u64::MAX]}]])
    );
    let plan: Value = rmp_serde::from_slice(&program).unwrap();
    for i in 0..5 {
        let mut forged = plan.clone();
        match i {
            0 => forged[2] = json!([]),
            1 => forged[2]
                .as_array_mut()
                .unwrap()
                .push(json!([plan[2][0][0], "other.json", null])),
            2 => forged[1] = json!("other.json"),
            3 => forged[2][0][2] = json!("0".repeat(64)),
            _ => forged[4].as_array_mut().unwrap().push(plan[4][0].clone()),
        }
        fs::write(&code, rmp_serde::to_vec(&forged).unwrap()).unwrap();
        cli(&["check", file], &[], false);
    }
    fs::write(&code, &program).unwrap();
    let changed = serde_json::to_vec(&json!({"a/b":[0]})).unwrap();
    fs::write(&target, &changed).unwrap();
    let delta = cli(&["diff", file], &[], true);
    assert_eq!(delta, json!([false, [["set", ["a/b", 0], 0]]]));
    cli(&["check", file], &[], false);
    cli(&["format", file], &[], false);
    let mut forged = plan;
    forged[5] = json!(hex::encode(Sha256::digest(changed)));
    fs::write(&code, rmp_serde::to_vec(&forged).unwrap()).unwrap();
    cli(&["check", file], &[], false);
    fs::remove_file(&target).unwrap();
    fs::write(&code, &program).unwrap();
    cli(&["restore", file], &[], true);
    assert_eq!(fs::read(&target).unwrap(), out);
    fs::remove_file(&code).unwrap();
    cli(&["check", file], &[], false);
    cli(&["emit", "bad.json"], br#"{"a":0,"a":1}"#, false);
    for value in [
        "18446744073709551616",
        "18446744073709551617",
        "-9223372036854775809",
        "1e-999",
        "1.000000000000000001",
    ] {
        cli(&["emit", "bad.json"], value.as_bytes(), false);
    }
    assert!(!tmp.join("bad.json").exists());
    cli(
        &["emit", "bounds.json"],
        br#"[-9223372036854775808,18446744073709551615,0.500,5e-1,"18446744073709551617"]"#,
        true,
    );
    cli(&["set", "../outer.json", "", "object"], &[], false);
    std::os::unix::fs::symlink(&target, tmp.join("link.json")).unwrap();
    cli(&["set", "link.json", "", "object"], &[], false);
    let ordered = serde_json::to_vec(&json!({"z":[1,2],"q":{"r":true}})).unwrap();
    cli(&["rows", "ordered.json"], &ordered, true);
    cli(&["check", "ordered.json"], &[], true);
    let read = tmp.join("target/debug");
    fs::create_dir_all(&read).unwrap();
    let src = tmp.join("src");
    fs::create_dir(&src).unwrap();
    let deps = read.join("wtn-zyme.d");
    let tree = fs::canonicalize(&tmp).unwrap();
    let trace = |names: &[&str]| {
        let mut s = format!("{}/target/debug/wtn-zyme:", tree.display());
        for name in names {
            fs::write(src.join(name), []).unwrap();
            s.push_str(&format!(" {}/src/{name}", tree.display()));
        }
        fs::write(&deps, s).unwrap();
    };
    trace(&["main.rs", "lib.rs", "a.rs"]);
    let observed = cli(&["audit"], &[], false);
    cli(&["bind", "bad"], &[], false);
    cli(&["bind", observed["digest"].as_str().unwrap()], &[], true);
    assert_eq!(cli(&["audit"], &[], true)["count"], 3);
    trace(&["main.rs", "lib.rs", "b.rs"]);
    let mismatch = cli(&["audit"], &[], false);
    assert_eq!(mismatch["missing"], json!(["src/a.rs"]));
    assert_eq!(mismatch["extra"], json!(["src/b.rs"]));
    let entry = "examples/wtn-zyme-trial.rs";
    let policy = "ci/trial-reads.json";
    let grant = serde_json::to_vec(
        &json!({"source":"ci/reads.json","entry":entry,"exclude":["src/main.rs"]}),
    )
    .unwrap();
    let edge = cli(&["emit", policy], &grant, true);
    fs::create_dir(tmp.join("examples")).unwrap();
    fs::write(tmp.join(entry), []).unwrap();
    fs::create_dir(read.join("examples")).unwrap();
    let trial = read.join("examples/wtn-zyme-trial.d");
    let bind = |paths: &[&str]| {
        let prefix = tree.display().to_string().replace(' ', "\\ ");
        let mut body = format!(
            "{prefix}/target/debug/examples/wtn-zyme-trial: {prefix}/{entry} {prefix}/src/lib.rs"
        );
        for item in paths {
            body.push_str(&format!(" {prefix}/src/{item}"));
        }
        fs::write(&trial, body).unwrap();
    };
    bind(&["a.rs"]);
    let row = cli(&["audit", "trial"], &[], true);
    assert_eq!(row["projection"], json!([policy, edge[4], "trial"]));
    assert_eq!(row["count"], 3);
    for names in [&["a.rs", "main.rs"][..], &["b.rs"], &["a.rs", "a.rs"], &[]] {
        bind(names);
        cli(&["audit", "trial"], &[], false);
    }
    bind(&["a.rs"]);
    cli(&["audit", "bundle"], &[], false);
    cli(&["audit", "other"], &[], false);
    fs::write(tmp.join(policy), grant).unwrap();
    cli(&["audit", "trial"], &[], false);
}

#[test]
fn semantic_paths_distinguish_absence_null_and_array_insertion() {
    let left = json!({"a":null,"k":[2,4],"skip":true});
    let right = json!({"b":null,"k":[2,3,4],"skip":true});
    let delta = json!([
        ["del", ["a"]],
        ["set", ["b"], null],
        ["splice", ["k"], 1, 0, [3]]
    ]);
    assert_eq!(json!(wtn_zyme::author::diff(&left, &right).unwrap()), delta);
    let mut a = Agent::open(None).unwrap();
    let page = task(&mut a, json!(["run", "diff", [left, right]]));
    assert_eq!(page["data"], delta);
    assert_eq!(
        a.tool(&json!({"call":"find","args":["json_writer"],"remaining":4096}))["data"][0][0],
        525
    );
}

#[test]
fn new_sessions_can_recover_only_the_pinned_read_or_retain() {
    let receipts: Value =
        serde_json::from_str(include_str!("../src/checks/confirmation.json")).unwrap();
    let batch = &receipts
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["batch"][2][3] == json!([25]))
        .unwrap()["batch"][4][0];
    let opening = hex::encode(include_bytes!("../fixtures/buyer-open-25.bin"));
    let mut issued = vec![];
    for (i, action) in [1, 0].into_iter().enumerate() {
        let grant = json!([
            batch[2][2],
            2,
            16,
            action,
            batch[4]["metrics"][i]["pair"][0]
        ]);
        let ticket = {
            let mut a = Agent::open(None).unwrap();
            task(&mut a, json!(["run", "checkpoint", [520, grant, opening]]))["data"][0].clone()
        };
        assert_eq!(ticket[0], "read");
        assert!(ticket.to_string().len() <= 96);
        let mut a = Agent::open(None).unwrap();
        let next = task(&mut a, json!(["run", "resume", [ticket, grant, opening]]));
        let result = &next["data"][0];
        let expected = drive(&mut a, json!([62, 8, 520, grant, opening]));
        if i == 0 {
            assert_eq!(
                result,
                &json!(["inspect", expected[1][1], expected[1][2], expected[1][3]])
            );
        } else {
            assert_eq!(
                result,
                &json!(["retain", expected[1][1], expected[1][2][1]])
            );
        }
        for k in 0..4 {
            let mut invalid = ticket.clone();
            invalid[k] = json!(0);
            let s = task(&mut a, json!(["run", "resume", [invalid, grant, opening]]));
            assert!(s.get("fault").is_some() && s.get("data").is_none());
        }
        let mut buyer = grant.clone();
        buyer[1] = json!(3);
        let s = task(&mut a, json!(["run", "resume", [ticket, buyer, opening]]));
        assert!(s.get("fault").is_some() && s.get("data").is_none());
        let s = task(&mut a, json!(["run", "resume", [ticket, grant, "00"]]));
        assert!(s.get("fault").is_some() && s.get("data").is_none());
        assert_eq!(task(&mut a, json!(["recent"]))["n"], 1);
        issued.push((ticket, grant));
    }
    let mut a = Agent::open(None).unwrap();
    let denied = task(
        &mut a,
        json!(["run", "resume", [issued[0].0, issued[1].1, opening]]),
    );
    assert!(denied.get("fault").is_some() && denied.get("data").is_none());
    assert_eq!(task(&mut a, json!(["recent"]))["n"], 0);
}

#[test]
fn feedback_only_follows_delivered_rows_and_cannot_export_their_payload() {
    let mut a = Agent::open(None).unwrap();
    let values = json!(["run","diff",[{"secret-path":1,"x":2},{"secret-path":2,"x":0}]]);
    let handle = a.tool(&json!({"call":"task","args":values,"take":0}));
    let id = &handle["ref"];
    let feedback = |status: &str, num: Value| json!(["feedback", id, status, num]);
    let submit = feedback("partial", json!(527));
    for offset in [1, 0] {
        assert!(task(&mut a, submit.clone()).get("fault").is_some());
        let command = task(&mut a, json!(["next", id]))["data"][0].clone();
        assert_eq!(command, json!({"get":id,"from":0}));
        assert_eq!(
            a.tool(&json!({"get":id,"from":offset,"take":1}))["data"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
    }
    let options = task(&mut a, json!(["next", id]));
    assert_eq!(options["data"][0][0], "feedback");
    for cap in options["data"][0][3].as_array().unwrap() {
        assert_eq!(
            drive(&mut a, json!([56, ["show", cap], 1024]))[1]["data"][0][0],
            *cap
        );
    }
    assert!(
        task(&mut a, feedback("secret-path", json!(527)))
            .get("fault")
            .is_some()
    );
    assert!(
        task(&mut a, feedback("partial", json!("private")))
            .get("fault")
            .is_some()
    );
    assert!(
        task(&mut a, feedback("partial", json!(999)))
            .get("fault")
            .is_some()
    );
    assert_eq!(task(&mut a, json!(["feedback"]))["n"], 0);
    for _ in 0..2 {
        let report = task(&mut a, submit.clone());
        assert_eq!(report["data"], json!([[1, "diff", "partial", 527]]));
        assert!(!report.to_string().contains("secret-path"));
    }
    assert!(
        task(&mut a, feedback("useful", json!(527)))
            .get("fault")
            .is_some()
    );
    assert_eq!(task(&mut a, json!(["feedback"]))["n"], 1);
    let next = task(&mut a, json!(["next", id]))["data"][0].clone();
    assert_eq!(a.tool(&next)["data"][0][0], 527);
    let edges = task(&mut a, json!(["edges", id]));
    assert_eq!(
        edges["data"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v[0] == "feedback")
            .count(),
        1
    );
    let mut b = Agent::open(None).unwrap();
    assert!(task(&mut b, submit).get("fault").is_some());
}

#[test]
fn approved_does_not_transfer_performance_or_dispatch_to_unknown_work() {
    let mut a = Agent::open(None).unwrap();
    let pinned: Value = serde_json::from_str(include_str!("../src/checks/approved.json")).unwrap();
    let data = &pinned["record"];
    let mut observed = data.clone();
    for metric in 520..=523 {
        let archived = drive(&mut a, json!([62, 9, metric]));
        let selected = drive(&mut a, json!([62, 9, metric, data]));
        assert_eq!(archived[1][0], selected[1][0]);
        assert_ne!(archived[1][1][1], selected[1][1][1]);
        assert_eq!(archived[1][1][4], false);
        assert_eq!(archived[1][2][1], pinned["source"]);
        assert_eq!(selected[1][2][0], "input");
        assert_eq!(archived[1][0][4], 12);
        assert_eq!(archived[1][0][2], if metric == 521 { 0 } else { 26 });
    }
    let c = &mut observed["confirmation"]["metrics"][0];
    c["samples"][0] = json!(
        (0..9)
            .map(|i| if i % 2 == 0 {
                [0, 100, 101]
            } else {
                [1, 101, 100]
            })
            .collect::<Vec<_>>()
    );
    c["ns"] = json!([100, 101]);
    let regressed = drive(&mut a, json!([62, 9, 522, observed]));
    assert_eq!(regressed[1][0][2], 0);
    assert_eq!(regressed[1][0][3], 0);
    for field in [
        "/v",
        "/approval",
        "/source",
        "/base",
        "/scope",
        "/loaded/0",
        "/external_evidence",
        "/confirmation/policy",
        "/confirmation/cases",
        "/confirmation/link",
        "/confirmation/checks/outcomes/2",
        "/confirmation/session",
        "/confirmation/series",
        "/confirmation/metrics/0/pair/2",
        "/confirmation/metrics/0/size/4",
        "/confirmation/metrics/0/raw",
        "/confirmation/metrics/0/above_idle",
        "/confirmation/metrics/0/samples/0/0/0",
        "/confirmation/metrics/0/ns/0",
        "/confirmation/metrics/0/met/0",
    ] {
        let mut changed = data.clone();
        *changed.pointer_mut(field).unwrap() = Value::Null;
        assert!(a.request(&json!([62, 9, 520, changed])).is_err(), "{field}");
    }
    let outcome = task(&mut a, json!(["run", "approved", [520]]));
    assert_eq!(outcome["data"][0][2], 26);
}

#[test]
fn legacy_encoding_and_metric_names_are_distinct_only_on_the_two_pinned_inputs() {
    for (name, encoding, n) in [
        ("delivery", "u16le(len)++utf8", 4),
        ("then_pack", "u8[]", 5),
    ] {
        let file = format!("ecosystem/equivalence/{name}.json");
        let view = |field: &str| {
            let mut out = vec![];
            wtn_zyme::author::run(
                &["view".to_owned(), file.clone(), field.to_owned()],
                std::io::empty(),
                &mut out,
            )
            .unwrap();
            let row: Value = serde_json::from_slice(&out).unwrap();
            assert_eq!(row[2], true);
            row[4].clone()
        };
        assert_eq!(view("/byte_encoding"), encoding);
        assert_eq!(view("/bytes").as_array().unwrap().len(), n);
        let input = std::fs::read(file).unwrap();
        assert!(wtn_zyme::author::run(&["render".to_owned()], &input[..], &mut vec![]).is_err());
    }
}

#[test]
fn no_followup_is_distinct_from_silence_and_only_an_explicit_zero_can_finish() {
    for (i, status) in ["blocked", "partial", "useful"].into_iter().enumerate() {
        let mut a = Agent::open(None).unwrap();
        let _ = task(&mut a, json!(["trial"]));
        assert_eq!(task(&mut a, json!(["run", "choice", [25, 1]]))["ref"], 2);
        let options = task(&mut a, json!(["next", 2]));
        assert_eq!(options["data"][0][4], json!([0, "none", 2]));
        let f = json!(["feedback", 2, status, 0]);
        for bad in [
            json!(["feedback", 2, status]),
            json!(["feedback", 1, status, 0]),
            json!(["feedback", 2, status, null]),
            json!(["feedback", 2, status, "0"]),
            json!(["feedback", 2, status, false]),
            json!(["feedback", 2, status, 123456]),
        ] {
            assert!(task(&mut a, bad).get("fault").is_some());
        }
        assert!(
            a.tool(&json!({"call":"task","args":f,"take":0,"remaining":4096}))
                .get("fault")
                .is_some()
        );
        assert_eq!(task(&mut a, json!(["feedback"]))["n"], 0);
        for _ in 0..2 {
            assert_eq!(
                task(&mut a, f.clone())["data"],
                json!([[2, "choice", status, 0]])
            );
        }
        assert_eq!(task(&mut a, json!(["feedback"]))["n"], 1);
        assert_eq!(
            task(&mut a, json!(["next", 2]))["data"],
            json!([["done", 2]])
        );
        assert!(
            task(&mut a, json!(["feedback", 2, status, 43]))
                .get("fault")
                .is_some()
        );
        for id in [43, 55, 56, 516, 517, 519, 525, 527] {
            let run = task(&mut a, json!(["run", "choice", [25, 1]]));
            let result = task(&mut a, json!(["feedback", run["ref"], status, id]));
            assert_eq!(result["data"][0], json!([1, "choice", status, id]));
            assert_eq!(
                task(&mut a, json!(["next", run["ref"]]))["data"][0]["args"],
                json!(["show", id])
            );
        }
        let report = task(&mut a, json!(["tally"]));
        let data = &report["data"][0];
        assert_eq!(data[2], 9);
        assert_eq!(data[3], 1);
        assert_eq!(data[5], json!([1, 1, 1, 1, 1, 1, 1, 1]), "{i}");
    }
}

#[test]
fn program_binds_the_received_ir_and_all_expanded_effects_before_commit() {
    use sha2::{Digest, Sha256};
    use wtn_zyme::book::program::{MAX_FRAME, Program};
    let mut a = Agent::open(None).unwrap();
    let pin = [42; 32];
    let rev = hex::encode(pin);
    let series = json!([3, 65536, [], [[2, [65530, 1, 65536], 0, [1, 1]]]]);
    let reads = json!([2, 65536, [[9], [10, 5], [65535, 65535]]]);
    let plan = drive(&mut a, json!([64, 78, rev, series, reads]));
    let frame = plan[3].as_str().unwrap().as_bytes();
    assert_eq!(frame, serde_json::to_vec(&[&series, &reads]).unwrap());
    let expanded = drive(
        &mut a,
        json!([64, 76, rev, series, [1, reads[1], reads[2]]]),
    );
    assert_eq!(plan[2], expanded[2]);
    let body = expanded[3].as_str().unwrap().as_bytes();
    assert!(body.len() > 1000 * frame.len());
    let tag: [u8; 32] = Sha256::new()
        .chain_update([64, 1, 78])
        .chain_update(pin)
        .chain_update((frame.len() as u32).to_le_bytes())
        .chain_update(frame)
        .chain_update(body)
        .finalize()
        .into();
    assert_eq!(plan[1], json!([78, 3, rev, hex::encode(tag)]));
    let (rows, ids) = Program::open(&pin, &tag, frame).unwrap().into_parts();
    assert_eq!(
        rows.as_bytes(),
        &body[..plan[2][3].as_u64().unwrap() as usize]
    );
    assert!(
        ids.eq([(9, None), (10, Some(5)), (65535, Some(65535))]
            .into_iter()
            .cycle()
            .take(65536))
    );
    assert!(Program::open(&[0; 32], &tag, frame).is_err());
    assert!(Program::open(&pin, &[0; 32], frame).is_err());
    assert!(Program::open(&pin, &tag, &[frame, b"\n"].concat()).is_err());
    assert!(Program::open(&pin, &tag, &vec![0; MAX_FRAME + 1]).is_err());
    let fixed = json!([3, 4, [], [[2, 0, 0, 1]]]);
    let twice = json!([3, 4, [], [[2, 0, 0, 1], [2, 0, 0, 1]]]);
    let x = drive(&mut a, json!([64, 78, rev, fixed, reads]));
    let y = drive(&mut a, json!([64, 78, rev, twice, reads]));
    assert_eq!(x[2], y[2]);
    assert_ne!(x[1], y[1]);
    for bad in [
        json!([64, 78, rev, [[2, 0, 0, 1]], reads]),
        json!([64, 78, rev, fixed, [1, 7, [[0]]]]),
        json!([64, 78, rev, fixed, [2, 1, [[0], [1]]]]),
        json!([64, 78, rev, fixed, [2, 65537, [[0]]]]),
        json!([64, 78, rev, fixed, [2, 4, [[0], [1, 65536]]]]),
        json!([64, 78, rev, fixed, [2, 65536, vec![[0]; 16384]]]),
        json!([64, 78, rev, [3, 65536, [], [[2, [1, 1], 0, 1]]], reads]),
    ] {
        assert!(a.request(&bad).is_err());
    }
    let result = task(
        &mut a,
        json!([
            "run",
            "plan_commit",
            [78, rev, vec![[2, 0, 0, 1]; 32], [[0], [0], [0]]]
        ]),
    );
    let expected = drive(
        &mut a,
        json!([64, 78, rev, [3, 32, [], [[2, 0, 0, 1]]], [2, 3, [[0]]]]),
    );
    assert_eq!(result["data"][0], expected, "{result}");
}

#[test]
fn commit_view_is_a_pure_revision_bound_lowering_for_rows_and_kernels() {
    let mut a = Agent::open(None).unwrap();
    let rev = "a1".repeat(32);
    let job: Value = serde_json::from_str(include_str!("../bridge/program.json")).unwrap();
    let rows = json!([[2, 9, 0, 6], [5, 9, 20, 3]]);
    let inputs = json!([[2, 9, 0, 2, 4], [5, 9, 20, 2, 1]]);
    let asks = json!([[9], [9, 20], [65535]]);
    let writes = "deposit a9 6\noffer c20 a9 3\n";
    let body = format!("{writes}balance a9\nbalance a9 c20\nbalance a65535\n");
    let out = drive(&mut a, json!([64, 76, rev, rows, asks]));
    assert_eq!(out[2], json!([2, 9, 3, writes.len(), body.len()]));
    assert_eq!(out[3], body);
    assert_eq!(out, drive(&mut a, json!([64, 76, rev, job, inputs, asks])));
    for (name, args) in [
        ("commit_view", json!([76, rev, rows, asks])),
        ("compile_commit_view", json!([76, rev, job, inputs, asks])),
    ] {
        assert_eq!(
            task(&mut a, json!(["run", name, args]))["data"],
            json!([out])
        );
    }
    for other in [
        json!([64, 74, rev, rows, asks]),
        json!([64, 76, "a0".repeat(32), rows, asks]),
        json!([64, 76, rev, rows, [[9, 20], [9], [65535]]]),
        json!([64, 76, rev, [rows[1], rows[0]], asks]),
    ] {
        assert_ne!(out[1][3], drive(&mut a, other)[1][3]);
    }
    for bad in [
        json!([64, 72, rev, rows, asks]),
        json!([64, 76, rev.to_uppercase(), rows, asks]),
        json!([64, 76, "ab", rows, asks]),
        json!([64, 76, rev, [], asks]),
        json!([64, 76, rev, rows, []]),
        json!([64, 76, rev, job, rows, asks]),
        json!([64, 76, rev, rows, [[0, 65536]]]),
        json!([64, 76, rev, rows, [[0, 1, 2]]]),
        json!([64, 76, rev, rows, [[false]]]),
        json!([64, 76, rev, [[7, 2, 2, 9]], asks]),
        json!([64, 76, rev, [[8, 2, 1, 0]], asks]),
        json!([64, 76, rev, [[2, 65536, 0, 6]], asks]),
        json!([64, 76, rev, rows, vec![0; 65537]]),
    ] {
        assert!(a.request(&bad).is_err());
    }
}

#[test]
fn one_commit_plan_seals_both_inputs_and_reuses_only_declared_rows() {
    let mut a = Agent::open(None).unwrap();
    let rev = "ab".repeat(32);
    let mut rows = vec![json!([2, 65535, 0, 16])];
    for i in 0..81 {
        rows.extend([
            json!([2, i % 7, 0, 12 + i]),
            json!([5, i % 7, 4 + 2 * i, 3]),
            json!([6, i % 7, 4 + 2 * i, 0]),
        ]);
    }
    let events = Value::Array(rows);
    let asks: Vec<_> = (0..2051).map(|i| [[0, 0], [1, 3], [2, 9]][i % 3]).collect();
    let v = task(
        &mut a,
        json!(["run", "plan_commit", [76, rev, events, asks]]),
    );
    let r = &v["data"];
    assert_eq!(v["n"], 5, "{v}");
    assert_eq!(r[1][1], 1);
    assert_eq!(r[1][2], 3);
    assert_eq!(r[2][1], 3);
    assert!(r[0][3].is_null());
    let actual = drive(&mut a, json!([64, 76, rev, events, asks]));
    assert_eq!(r[0], json!([64, actual[1], actual[2], null]));
    let page = json!([[65535], [0, 1], [1, 2], [6]]);
    assert_eq!(
        drive(&mut a, json!([57, events, page])),
        drive(&mut a, json!([57, r[3], page]))
    );
    let id = &v["ref"];
    let args = json!([76,rev,{"2":[id,3]},{"2":[id,4]}]);
    let grant = json!([[2, [id, 3]], [3, [id, 4]]]);
    assert!(!task(&mut a, json!(["run", "commit_view", args]))["fault"].is_null());
    assert_eq!(
        task(&mut a, json!(["scoped", "commit_view", args, grant]))["data"][0],
        r[0]
    );
    assert_eq!(
        task(&mut a, json!(["run", "plan_writes", [events]]))["data"][0][2],
        r[3]
    );
    let changed = drive(&mut a, json!([64, 76, "ff".repeat(32), r[3], r[4]]));
    assert_ne!(changed[1][3], r[0][1][3]);
    assert_eq!(changed[2], r[0][2]);
}

#[test]
fn generated_writes_preserve_every_byte_and_recheck_late_faults() {
    let mut a = Agent::open(None).unwrap();
    let rev = "3a".repeat(32);
    let rows: Vec<_> = (0..65536)
        .map(|i| [2, (i + 65530) % 65536, 0, 1 + i])
        .collect();
    let planned = drive(&mut a, json!([64, 3, rows]));
    assert_eq!(
        planned[2],
        json!([3, 65536, [], [[2, [65530, 1, 65536], 0, [1, 1]]]])
    );
    for mode in [74, 76] {
        let reads = json!([[0], [65535, 65535], [4, 3]]);
        let mut full = drive(&mut a, json!([64, mode, rev, rows, [1, 65536, reads]]));
        assert_eq!(
            full,
            drive(
                &mut a,
                json!([64, mode, rev, planned[2], [1, 65536, reads]])
            )
        );
        full[3] = Value::Null;
        assert_eq!(
            full,
            drive(
                &mut a,
                json!([64, mode, rev, planned[2], [2, 65536, reads]])
            )
        );
    }
    let last = json!([3, 65536, [], [[2, [1, 1], 0, 4]]]);
    assert_eq!(
        a.request(&json!([64, 76, rev, last, [[0]]])).unwrap_err(),
        (27, 65535)
    );
    let invalid = [
        json!([3, 0, [], [[2, 0, 0, 1]]]),
        json!([3, 65537, [], [[2, 0, 0, 1]]]),
        json!([3, 1, [], []]),
        json!([3, 1, [[2, 0, 0, 1]], [[2, 0, 0, 1]]]),
        json!([3, 17, vec![[2, 0, 0, 1]; 17], [[2, 0, 0, 1]]]),
        json!([3, 66, [], vec![[2, 0, 0, 1]; 65]]),
        json!([3, 2, [], [[[2, 1], 0, 0, 1]]]),
        json!([3, 2, [], [[2, [0, 0], 0, 1]]]),
        json!([3, 2, [], [[2, [0, 1, 0], 0, 1]]]),
        json!([3, 2, [], [[2, [0, 1, 65537], 0, 1]]]),
        json!([3, 2, [], [[2, [0, u64::MAX], 0, 1]]]),
        json!([3, 2, [], [[2, 0, 0, [999999999, 2]]]]),
        json!([3, 2, [], [[7, 0, [1, 1, 2], 10]]]),
    ];
    for bad in invalid {
        for op in [
            json!([57, bad, [[0]]]),
            json!([64, 76, rev, bad, [2, 1, [[0]]]]),
        ] {
            assert!(a.request(&op).is_err(), "{op}");
        }
    }
}

#[test]
fn bounded_write_search_never_assumes_a_period_or_a_wrap() {
    let mut agent = Agent::open(None).unwrap();
    let rev = "55".repeat(32);
    for len in [1, 2, 3, 4, 5, 7, 19, 63, 96, 255, 8193] {
        for step in [0, 1, 2, 7, 13] {
            let mut events: Vec<_> = (0..len).map(|i| [3, (i * step + 7) % 13, 0, 9]).collect();
            if len > 3 {
                events[len - 1][1] = 77;
            }
            let selected = drive(&mut agent, json!([64, 3, events]));
            let raw = serde_json::to_vec(&events).unwrap().len();
            let used = serde_json::to_vec(&selected[2]).unwrap().len();
            assert!(used <= raw);
            assert_eq!(selected[1][3], raw);
            assert_eq!(selected[1][4], used);
            assert_eq!(
                drive(&mut agent, json!([64, 74, rev, selected[2], [[5]]])),
                drive(&mut agent, json!([64, 74, rev, events, [[5]]]))
            );
        }
    }
    let ambiguous = json!([[2, 0, 0, 1], [2, 2, 0, 1], [2, 4, 0, 1], [2, 3, 0, 1]]);
    assert_eq!(drive(&mut agent, json!([64, 3, ambiguous]))[2], ambiguous);
}

#[test]
fn supply_ignores_stranded_outputs_but_keeps_spend_and_rejects_duplicate_lines() {
    let mut a = Agent::open(None).unwrap();
    let rev = "ab".repeat(32);
    let terms = json!([0, 3, 14, 14, 0, 11, 11, 15]);
    let active = json!([[1, 1, 4, 32, 1], [2, 0, 3, 4, 2]]);
    let rapid = json!([3, 3, 7, 7, 0, 2]);
    let quotes = json!([
        [rev, "0".repeat(64), [rapid]],
        [rev, "1".repeat(64), [rapid, [4, 0, 4, 4, 0, 1]]],
        ["f".repeat(64), "2".repeat(64), [rapid]],
        [rev, "3".repeat(64), [[5, 5, 1, 1, 0, 2]]],
        [rev, "4".repeat(64), [[6, 3, 2, 2, 4, 2]]],
        [rev, "5".repeat(64), [[7, 0, 2, 2, 0, 4]]]
    ]);
    let mut req = json!([65, rev, terms, active, quotes]);
    let out = drive(&mut a, req.clone());
    assert_eq!(out[1], json!([1, 5, false]));
    assert_eq!(out[2], json!([7, 1, 2, 2]));
    assert_eq!(
        out[3],
        json!([
            [0, 0, 7, 7, 0],
            [1, 20, 11, 11, 2],
            [2, 1, 7, 7, 0],
            [3, 2, 1, 1, 0],
            [4, 8, 2, 2, 0],
            [5, 0, 2, 2, 0]
        ])
    );
    assert_eq!(
        task(
            &mut a,
            json!(["run", "supply_review", [rev, terms, active, quotes]])
        )["data"],
        json!([out])
    );
    assert_eq!(drive(&mut a, json!([65]))[0], 19);
    req[2] = json!([0, 3, 18, 23, 1, 11, 11, 15]);
    let roomy = drive(&mut a, req.clone());
    assert_eq!(roomy[3][1][1], 16);
    assert_ne!(roomy[4], out[4]);
    req[3] = json!([[1, 1, 4, 32, 1], [2, 0, 3, 4, 2], [8, 0, 2, 0, 4]]);
    assert_eq!(drive(&mut a, req.clone())[1], json!([0, null, false]));
    req[3] = active;
    req[4] = json!([[rev, "3".repeat(64), [[5, 0, 7, 7, 0, 3]]]]);
    assert_eq!(drive(&mut a, req.clone())[1], json!([1, 0, false]));
    for terms in [
        [0, 3, 13, 14, 0, 7, 7, 15],
        [0, 3, 14, 14, 1, 7, 7, 15],
        [0, 3, 14, 14, 0, 6, 7, 15],
        [0, 3, 14, 14, 0, 7, 6, 15],
    ] {
        req[2] = json!(terms);
        assert_eq!(drive(&mut a, req.clone())[1], json!([2, null, false]));
    }
}

#[test]
fn supply_matches_all_closed_supersets_for_three_item_cycles() {
    let mut a = Agent::open(None).unwrap();
    let rev = "1".repeat(64);
    for bits in 0..512 {
        let takes = [bits & 7, (bits >> 3) & 7, bits >> 6];
        let orders = takes
            .iter()
            .enumerate()
            .map(|(j, x)| json!([j, 0, 1, x, 1 << j]))
            .collect::<Vec<_>>();
        for have in [0, 1, 3, 7] {
            let least = (0..8)
                .filter(|s| {
                    have & !s == 0
                        && takes
                            .iter()
                            .enumerate()
                            .all(|(j, x)| x & !s != 0 || s & (1 << j) != 0)
                })
                .fold(7, |x, y| x & y);
            let r = drive(
                &mut a,
                json!([65, rev, [have, 7, 3, 0, 0, 0, 0, 0], orders, []]),
            );
            assert_eq!(r[2][1], least, "{bits} {have}");
            assert_eq!(r[2][3], 7 ^ least);
            assert_eq!(r[1][0], if least == 7 { 0 } else { 2 });
        }
    }
}

#[test]
fn supply_handles_the_last_bit_and_rejects_ambiguous_or_overflowed_inputs() {
    let mut a = Agent::open(None).unwrap();
    let rev = "3".repeat(64);
    let high = 1u64 << 63;
    let terms = json!([0, high, u64::MAX, u64::MAX, 0, u64::MAX, u64::MAX, high]);
    let orders = (1..64)
        .map(|i| json!([i, 0, 1, high, 1]))
        .collect::<Vec<_>>();
    let quotes = json!([[rev, rev, [[64, 63, 1, 0, 0, high]]]]);
    let mut frame = json!([65, rev, terms, orders, quotes]);
    let r = drive(&mut a, frame.clone());
    assert_eq!(r[2][2], high - 1);
    assert_eq!(r[1], json!([1, 0, false]));
    for bad in [
        json!([[1, 0, u64::MAX, 0, 1], [2, 0, 1, 0, 1]]),
        json!([[1, 1, 1, 0, 1], [1, 1, 1, 0, 2]]),
        json!([[64, 0, 1, 0, 1]]),
        json!([[1, 2, 1, 0, 1]]),
        json!([[1, 0, 1, 0, 0]]),
    ] {
        frame[3] = bad;
        assert!(a.request(&frame).is_err());
    }
    frame[3] = json!([]);
    for bad in [
        json!([quotes[0], quotes[0]]),
        json!([[rev, rev, []]]),
        json!([[rev, rev, [[1, 64, 1, 1, 0, 1]]]]),
        json!([[rev, rev, [[1, 0, 1, 1, 0, 1], [1, 0, 2, 2, 0, 2]]]]),
    ] {
        frame[4] = bad;
        assert!(a.request(&frame).is_err());
    }
    frame[4] = json!([[rev, rev, [[64, 63, u64::MAX, 1, 0, high]]]]);
    assert_eq!(drive(&mut a, frame)[3][0][1], 4);
}

#[test]
fn delivery_checks_preserve_each_id_without_returning_the_body() {
    use sha2::{Digest, Sha256};
    let mut a = Agent::open(None).unwrap();
    let digest = |s: &str| hex::encode(Sha256::digest(s.as_bytes()));
    let left = "delivery A";
    let right = "delivery B";
    let expected = json!([
        ["order.1", digest(left)],
        ["order.2", digest(right)],
        ["copy", digest(left)]
    ]);
    let page = json!({"items":[left,right,0]});
    let out = drive(&mut a, json!([66, expected, page]));
    assert_eq!(out[1], json!([true, null, false]));
    assert_eq!(out[2], json!([0, 0, 0]));
    assert!(!out.to_string().contains("delivery"));
    assert_eq!(
        task(&mut a, json!(["run", "delivery_check", [expected, page]]))["data"],
        json!([out])
    );
    assert_eq!(
        drive(&mut a, json!([66,expected,{"items":[left,right,left]}])),
        out
    );
    let mismatch = drive(&mut a, json!([66,expected,{"items":[left,0,0]}]));
    assert_eq!(mismatch[2], json!([0, 2, 0]));
    assert_ne!(mismatch[3], out[3]);
    assert_eq!(
        drive(&mut a, json!([66,expected,{"items":[left],"next_index":1}]))[1],
        json!([false, 1, false])
    );
    let hidden = json!({"withheld":"not_paid","bytes":10,"sha256":digest(left)});
    let report = drive(
        &mut a,
        json!([66,expected,{"items":[hidden,{"id":"order.2","error":"absent"},"wtn-z1:10:data"]}]),
    );
    assert_eq!(report[2], json!([3, 4, 5]));
    assert_eq!(
        drive(&mut a, json!([66,[["x",null]],{"items":[left]}]))[2],
        json!([1])
    );
    for invalid in [
        json!({"items":[left,0,1]}),
        json!({"items":[0,right,left]}),
        json!({"items":[2,right,left]}),
        json!({"items":[hidden,0,left]}),
        json!({"items":[left]}),
        json!({"items":[left],"next_index":2}),
        json!({"items":[left,right,left],"next_index":3}),
        json!({"items":[left,right,left],"revision":"snapshot"}),
        json!({"items":[left,{"id":"other","error":"missing"},left]}),
        json!({"positions":[0,0,0],"rows":[[4]]}),
    ] {
        assert!(a.request(&json!([66, expected, invalid])).is_err());
    }
    assert!(
        a.request(&json!([66,[["x",null],["x",null]],{"items":[left,right]}]))
            .is_err()
    );
}

#[test]
fn delivery_route_checks_all_baselines_and_exact_thresholds() {
    let mut a = Agent::open(None).unwrap();
    let table = json!([
        [100, 200, 100, 100],
        [100, 200, 100, 100],
        [100, 200, 100, 100],
        [97, 206, 103, 97]
    ]);
    let ok = json!([67, 3, 0, false]);
    assert_eq!(drive(&mut a, json!([67, 2, table])), ok);
    assert_eq!(
        task(&mut a, json!(["run", "delivery_route", [2, table]]))["data"],
        json!([ok])
    );
    assert_eq!(
        drive(&mut a, json!([67, 1, table])),
        json!([67, 1, 8, false])
    );
    let job = drive(&mut a, json!([67]));
    assert_eq!(job[0], 19);
    assert_eq!(drive(&mut a, job)[0], 19);
    for j in 0..4 {
        let mut v = table.clone();
        v[3][j] = json!(v[3][j].as_u64().unwrap() + 1);
        assert_eq!(drive(&mut a, json!([67, 256, v])), json!([67, 1, 7, false]));
    }
    for i in 0..3 {
        let mut v = table.clone();
        v[i][0] = json!(99);
        assert_eq!(
            drive(&mut a, json!([67, 256, v])),
            json!([67, 1, 1 << i, false])
        );
    }
    for (row, col, x) in [(0, 0, 0), (1, 3, 101), (2, 0, 201), (3, 2, u64::MAX)] {
        let mut v = table.clone();
        v[row][col] = json!(x);
        assert!(a.request(&json!([67, 256, v])).is_err());
    }
}

fn reading(bodies: &[&str], repeat: bool, budget: usize, modern: bool) -> Value {
    use sha2::{Digest, Sha256};
    let exe = "a".repeat(64);
    let metrics = json!([
        [100, 120, 100, 100],
        [100, 120, 100, 100],
        [100, 120, 100, 100],
        [70, 90, 99, 50]
    ]);
    let profile = json!([
        [
            exe,
            "--buyer",
            modern,
            bodies.len(),
            bodies[0].len(),
            repeat
        ],
        metrics,
        metrics
    ]);
    let p = drive(&mut Agent::open(None).unwrap(), json!([68, profile]));
    let wanted = bodies
        .iter()
        .enumerate()
        .map(|(i, text)| {
            json!([
                format!("k{i}"),
                hex::encode(Sha256::digest(text.as_bytes())),
                text.len()
            ])
        })
        .collect::<Vec<_>>();
    json!([69, [exe, "--buyer", modern, p[1], budget], profile, wanted])
}

fn response(id: usize, page: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"result":{"structuredContent":page,"content":[],"resultType":"complete"}})
}

#[test]
fn delivery_holdout_veto_only_permits_serial_reads() {
    let mut a = Agent::open(None).unwrap();
    let mut start = reading(&["foo", "bar"], false, 0, false);
    for sample in 1..=2 {
        let mut data = start[2].clone();
        data[sample][3][2] = 104.into();
        let decision = drive(&mut a, json!([68, data]));
        assert_eq!(decision[2], 1);
        assert_eq!(decision[3][sample - 1], 7);
        assert_eq!(
            task(&mut a, json!(["run", "delivery_profile", [data]]))["data"],
            json!([decision])
        );
    }
    start[2][2][3][0] = 89.into();
    start[2][2][3][1] = 124.into();
    assert!(a.request(&start).is_err());
    start[1][3] = drive(&mut a, json!([68, start[2]]))[1].clone();
    let mut step = drive(&mut a, start);
    let token = step[1].clone();
    for (i, text) in ["foo", "bar"].iter().enumerate() {
        assert_eq!(step[3]["params"]["name"], "read");
        assert_eq!(
            step[3]["params"]["arguments"],
            json!({"id":format!("k{i}")})
        );
        let mut reply = response(i + 1, json!({"value":text}));
        reply["result"]
            .as_object_mut()
            .unwrap()
            .remove("resultType");
        step = drive(&mut a, json!([69, token, reply]));
    }
    assert_eq!(step, json!([69, token, 2, null]));
}

#[test]
fn delivery_cursor_uses_only_the_verifiable_prefix_and_resets_references() {
    let mut a = Agent::open(None).unwrap();
    let start = reading(&["zzz"; 5], true, 9, true);
    let first = drive(&mut a, start.clone());
    let token = &first[1];
    assert_eq!(first[3]["params"]["name"], "reads");
    assert_eq!(
        first[3]["params"]["arguments"],
        json!({"ids":["k0","k1"],"max_bytes":9,"same_text":true})
    );
    let page = |id, next, items| {
        json!([
            69,
            token,
            response(id, json!({"items":items,"next_index":next}))
        ])
    };
    let next = drive(&mut a, page(1, json!(1), json!(["zzz"])));
    assert_eq!(next[2], 1);
    assert_eq!(next[3]["params"]["arguments"]["ids"], json!(["k1", "k2"]));
    assert_eq!(next[3]["id"], 2);
    let ok = drive(&mut a, page(2, Value::Null, json!(["zzz", 0])));
    assert_eq!(ok[2], 3);
    assert_eq!(ok[3]["params"]["arguments"]["ids"], json!(["k3", "k4"]));
    let last = page(4, Value::Null, json!(["zzz", 0]));
    assert_eq!(drive(&mut a, last.clone()), json!([69, token, 5, null]));
    assert!(a.request(&last).is_err());
    drive(&mut a, start);
    drive(&mut a, page(1, json!(1), json!(["zzz"])));
    assert!(a.request(&page(2, Value::Null, json!([0, 0]))).is_err());
    assert!(a.request(&page(2, Value::Null, json!(["zzz", 0]))).is_err());
}

#[test]
fn delivery_stream_rejects_skips_unknown_untrusted_or_crossed_reads_and_drops_state() {
    let mut a = Agent::open(None).unwrap();
    let start = reading(&["foo", "bar"], false, 13, true);
    for (idx, value) in [
        (0, json!("b".repeat(64))),
        (1, json!("--ledger-buyer")),
        (2, json!(false)),
        (3, Value::Null),
        (4, json!(6)),
        (4, json!(1048577)),
    ] {
        let mut bad = start.clone();
        bad[1][idx] = value;
        assert!(a.request(&bad).is_err());
    }
    for (idx, value) in [
        (0, json!("k0")),
        (1, start[3][0][1].clone()),
        (1, Value::Null),
        (2, json!(4)),
    ] {
        let mut bad = start.clone();
        bad[3][1][idx] = value;
        assert!(a.request(&bad).is_err());
    }
    let mut other = start[2].clone();
    other[2][3][3] = 49.into();
    assert!(a.request(&json!([68, other])).is_err());
    let ok = response(1, json!({"items":["foo","bar"],"next_index":null}));
    let mut bad = vec![];
    for (key, value) in [
        ("jsonrpc", json!("1.0")),
        ("id", json!(2)),
        ("error", Value::Null),
    ] {
        let mut r = ok.clone();
        r[key] = value;
        bad.push(r);
    }
    for (key, value) in [
        ("isError", json!(true)),
        ("resultType", json!("incomplete")),
        ("content", json!(["foo"])),
    ] {
        let mut r = ok.clone();
        r["result"][key] = value;
        bad.push(r);
    }
    for page in [
        json!({"items":[],"next_index":0}),
        json!({"items":["foo"],"next_index":2}),
        json!({"items":["foo","bar"],"next_index":2}),
        json!({"items":["foo","bar"]}),
        json!({"items":["bar","foo"],"next_index":null}),
        json!({"items":["foo",0],"next_index":null}),
        json!({"items":["foo","bar","baz"],"next_index":null}),
        json!({"items":["foo","bar"],"revision":"shifted","next_index":null}),
        json!({"items":[{"withheld":"not_paid"}],"next_index":1}),
        json!({"items":[{"id":"k0","error":"absent"}],"next_index":1}),
    ] {
        bad.push(response(1, page));
    }
    for reply in bad {
        let first = drive(&mut a, start.clone());
        assert!(a.request(&json!([69, first[1], reply])).is_err());
        assert!(a.request(&json!([69, first[1], ok])).is_err());
    }
    let first = drive(&mut a, start.clone());
    assert!(a.request(&json!([69, "wrong", ok])).is_err());
    assert!(a.request(&json!([69, first[1], ok])).is_err());
    drive(&mut a, start.clone());
    assert!(a.request(&start).is_err());
    drive(&mut a, start);
    assert_eq!(
        drive(&mut a, json!([69, first[1], ok])),
        json!([69, first[1], 2, null])
    );
}

#[test]
fn delivery_lookup_resolves_exact_scopes_and_streams_without_resending_profiles() {
    let mut a = Agent::open(None).unwrap();
    let doc: Value = serde_json::from_str(include_str!("../src/checks/reads.json")).unwrap();
    let header = drive(&mut a, json!([70, []]));
    assert_eq!(header[1], doc["source"]);
    assert_eq!(header[2], doc["artifact"]);
    assert_eq!(header[5], 20);
    assert_eq!(doc["v"], 2);
    assert!(doc["artifact"][1].as_str().unwrap().starts_with("sha256:"));
    let mut keys = std::collections::BTreeSet::new();
    let mut pins = std::collections::BTreeSet::new();
    for row in doc["executed"].as_array().unwrap() {
        let scope = &row[0];
        assert!(keys.insert(scope.to_string()));
        let found = drive(&mut a, json!([70, scope]));
        assert_eq!(found[1], header[1][1]);
        assert_eq!(found[2], *scope);
        assert_eq!(found[4], row[3]);
        assert_eq!(found[5], row[4]);
        assert_eq!(
            task(&mut a, json!(["run", "delivery_lookup", [scope]]))["data"],
            json!([found])
        );
        if row[1] != 3 || row[5] != true {
            assert!(found[6].is_null());
            continue;
        }
        let host = &found[6];
        assert!(pins.insert(host[3].clone().to_string()));
        let profile = &doc["profiles"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["pin"] == host[3])
            .unwrap()["profile"];
        let n = scope[2].as_u64().unwrap() as usize;
        let manifest = (0..n)
            .map(|i| {
                json!([
                    format!("id{i}"),
                    format!("{:064x}", if scope[4] == true { 0 } else { i }),
                    scope[3]
                ])
            })
            .collect::<Vec<_>>();
        let begin = |host: &Value, payload: &Value| json!([69, host, payload, manifest]);
        let mut other = host.clone();
        other[0] = json!("0".repeat(64));
        assert!(a.request(&begin(&other, &Value::Null)).is_err());
        other[3] = json!("1".repeat(64));
        assert!(a.request(&begin(&other, &Value::Null)).is_err());
        let mut x = Agent::open(None).unwrap();
        let mut y = Agent::open(None).unwrap();
        let compact = drive(&mut x, begin(host, &Value::Null));
        assert_eq!(compact, drive(&mut y, begin(host, profile)));
        assert_eq!(compact[3]["params"]["name"], "reads");
    }
    assert_eq!(keys.len(), 20);
    assert_eq!(pins.len(), doc["profiles"].as_array().unwrap().len());
    for query in [
        json!([]),
        json!(["--buyer", true, 7, 7, false]),
        json!(["--buyer", 1, 256, 7, false]),
        json!(["--seller", true, 256, 7, false]),
    ] {
        if query.as_array().unwrap().is_empty() {
            assert_eq!(drive(&mut a, json!([70, query])), header);
        } else {
            assert!(a.request(&json!([70, query])).is_err());
        }
    }
}

#[test]
fn read_plans_preserve_every_cursor_tail_and_header_across_both_hosts() {
    let mut agent = Agent::open(None).unwrap();
    let rev = "01".repeat(32);
    let rows = json!([[2, 9, 0, 6]]);
    let inputs = json!([[2, 9, 0, 2, 4]]);
    let job: Value = serde_json::from_str(include_str!("../bridge/program.json")).unwrap();
    let pattern = json!([[9], [9, 0], [65535, 65535], [0, 1], [65535]]);
    let bytes = |v: &Value| serde_json::to_vec(v).unwrap().len();
    for total in [1, 2, 5, 6, 14, 15, 17, 99, 100, 101] {
        let asks = Value::Array((0..total).map(|i| pattern[i % 5].clone()).collect());
        for kind in [1, 2] {
            let plan = drive(&mut agent, json!([64, kind, asks]));
            assert_eq!(
                plan[1],
                json!([total, total.min(5), bytes(&asks), bytes(&plan[2])])
            );
            assert_eq!(
                task(&mut agent, json!(["run", "plan_reads", [kind, asks]]))["data"][0],
                plan
            );
            if kind == 1 {
                assert!(bytes(&plan[2]) <= bytes(&asks));
                assert_eq!(
                    plan[2] == asks,
                    total <= 6 && bytes(&asks) <= bytes(&json!([1, total, pattern]))
                );
            }
            for host in [74, 76] {
                let mut full = drive(&mut agent, json!([64, host, rev, rows, asks]));
                if kind == 2 {
                    full[3] = Value::Null;
                }
                assert_eq!(
                    drive(&mut agent, json!([64, host, rev, rows, plan[2]])),
                    full
                );
                assert_eq!(
                    drive(&mut agent, json!([64, host, rev, job, inputs, plan[2]])),
                    full
                );
            }
        }
    }
    let header = drive(
        &mut agent,
        json!([64, 76, rev, rows, [2, 65536, [[65535, 65535]]]]),
    );
    assert_eq!(header[2][2], 65536);
    assert_eq!(
        header[2][4],
        "deposit a9 6\n".len() + 65536 * "balance a65535 c65535\n".len()
    );
    assert!(header[3].is_null() && bytes(&header) < 200);
    assert_eq!(
        task(
            &mut agent,
            json!([
                "run",
                "commit_view",
                [76, rev, rows, [2, 65536, [[65535, 65535]]]]
            ])
        )["data"],
        json!([header])
    );
    for bad in [
        json!([0, 1, [[1]]]),
        json!([3, 1, [[1]]]),
        json!([1, 0, [[1]]]),
        json!([1, 1, [[0], [1]]]),
        json!([2, 3, []]),
        json!([1, 65537, [[0]]]),
        json!([2, 3, [[0], [65536]]]),
        json!([1, 2, [[0], [1, 65536]]]),
        json!([2, 3, [[0], [1, 2, 3]]]),
        json!([2, 3, [1, 1, [[1]]]]),
        json!([2, 1, [[1]], 0]),
        json!([2, -1, [[1]]]),
        json!([2, "1", [[1]]]),
    ] {
        assert!(agent.request(&json!([64, 76, rev, rows, bad])).is_err());
    }
    for bad in [
        json!([64, 0, [[1]]]),
        json!([64, 1, []]),
        json!([64, 2, [[0], [65536]]]),
        json!([64, 1, [[0, null]]]),
    ] {
        assert!(agent.request(&bad).is_err());
    }
}

#[test]
fn actor_periods_never_imply_cursor_or_permit_reuse() {
    use wtn_zyme::book::{MAX_EVENTS, post::Reads};
    for end in [0, 1, 65, 513, 32770, MAX_EVENTS - 1, MAX_EVENTS] {
        let mut reads = Reads::default();
        let at = |i: usize| {
            let id = if i == end { 65535 } else { (i % 64) as u16 };
            let cursor = match i % 7 {
                0 => Some(0),
                4 => Some(i as u16),
                _ => None,
            };
            (id, cursor)
        };
        for i in 0..MAX_EVENTS {
            let (who, from) = at(i);
            reads.push(who, from).unwrap();
        }
        assert_eq!(reads.push(0, None), Err((4, MAX_EVENTS)));
        if end == MAX_EVENTS {
            assert_eq!(reads.layout()[1], 64);
        }
        if end == MAX_EVENTS - 1 {
            assert_eq!(reads.layout()[1], MAX_EVENTS);
        }
        assert!(reads.replay().eq((0..MAX_EVENTS).map(at)));
    }
}

#[test]
fn overlapping_read_plans_choose_the_shortest_exact_period() {
    let mut agent = Agent::open(None).unwrap();
    let atoms = [json!([9]), json!([9, 0]), json!([65535, 65535])];
    let bytes = |v: &Value| serde_json::to_vec(v).unwrap().len();
    for n in 1..=8 {
        for mut bits in 0..3usize.pow(n) {
            let asks: Vec<_> = (0..n)
                .map(|_| {
                    let atom = atoms[bits % 3].clone();
                    bits /= 3;
                    atom
                })
                .collect();
            let len = asks.len();
            let p = (1..=len)
                .find(|&p| (p..len).all(|i| asks[i] == asks[i % p]))
                .unwrap();
            let literal = Value::Array(asks);
            for kind in [1, 2] {
                let cycle = json!([kind, len, &literal.as_array().unwrap()[..p]]);
                let best = if kind == 1 && bytes(&literal) <= bytes(&cycle) {
                    &literal
                } else {
                    &cycle
                };
                let row = drive(&mut agent, json!([64, kind, literal]));
                assert_eq!(row[1], json!([len, p, bytes(&literal), bytes(best)]));
                assert_eq!(row[2], *best);
            }
        }
    }
}

#[test]
fn repeated_prefix_is_bound_to_every_query_and_last_divergence() {
    let mut agent = Agent::open(None).unwrap();
    let rev = "02".repeat(32);
    let ops = json!([[2, 9, 0, 6]]);
    let n = wtn_zyme::book::MAX_EVENTS;
    let scope: Value = serde_json::from_str(include_str!("../proof/ledger/scope.json")).unwrap();
    let evidence = &scope["kernel"]["commit_view"]["overlap"];
    let pattern = &evidence["queries"][2];
    assert_eq!(evidence["op"], 64);
    assert_eq!(evidence["queries"], json!([1, n, [[9], [9, 0], [9]]]));
    let mut rows = Value::Array((0..n).map(|i| pattern[i % 3].clone()).collect());
    let bytes = serde_json::to_vec(&rows).unwrap().len();
    assert_eq!(evidence["prior"][1], json!([n, n, bytes, bytes]));
    for kind in [1, 2] {
        let plan = drive(&mut agent, json!([64, kind, rows]));
        assert_eq!(plan[1], evidence["observed"]);
        assert_eq!(
            plan[1],
            json!([n, 3, bytes, serde_json::to_vec(&plan[2]).unwrap().len()])
        );
        assert_eq!(plan[2], json!([kind, n, pattern]));
        for mode in [74, 76] {
            let mut expected = drive(&mut agent, json!([64, mode, rev, ops, rows]));
            if kind == 2 {
                expected[3] = Value::Null;
            }
            assert_eq!(
                drive(&mut agent, json!([64, mode, rev, ops, plan[2]])),
                expected
            );
        }
    }
    rows[n - 1] = json!([9, 65535]);
    let stopped = drive(&mut agent, json!([64, 1, rows]));
    assert_eq!(stopped[1][1], n);
    assert_eq!(stopped[2], rows);
    rows[n - 1] = json!([9, 65536]);
    assert!(agent.request(&json!([64, 1, rows])).is_err());
}

#[test]
fn recover_reward_is_scoped_to_observed_transfer_terms() {
    let mut agent = Agent::open(None).unwrap();
    let scope: Value = serde_json::from_str(include_str!("../proof/ledger/scope.json")).unwrap();
    let proof = &scope["kernel"]["transfer"];
    let expected = json!({"claim":format!("demand-{}", "1".repeat(64)), "phase":"given",
        "payer":"pool","by":"mina","amount":100});
    let mut observed = expected.clone();
    observed["today"] = json!(2);
    let mut other = expected.clone();
    other["amount"] = json!(200);
    let revision = "ab".repeat(32);
    let page = json!({"revision":revision,"items":[observed,{"error":"missing"},observed]});
    let check = |a: &mut Agent, args: Value| {
        let out = task(a, json!(["run", "recover_reward", args]));
        let report = &out["data"][0];
        assert_eq!(
            *report,
            json!({"terms":report["terms"],"retry":false,"dispatch":false,"attribution":null}),
            "{out}"
        );
        report["terms"].clone()
    };
    let checked = [
        json!([true, expected, observed]),
        json!([true, other, observed]),
        json!([false, expected, observed]),
        json!([true,expected,{"isError":true}]),
        json!([true, [expected, expected, other], page]),
    ]
    .map(|args| check(&mut agent, args));
    assert_eq!(json!(checked), proof["sample"]);
    assert_eq!(
        json!(checked),
        json!([[0], [16], [null], [null], [0, null, 16]])
    );
    for i in 0..32 {
        let mut row = observed.clone();
        for (j, field) in proof["terms"].as_array().unwrap().iter().enumerate() {
            if (i & (1 << j)) != 0 {
                row[field.as_str().unwrap()] =
                    json!(["other", "paid", "backup", "bee", 200])[j].clone();
            }
        }
        assert_eq!(check(&mut agent, json!([true, expected, row])), json!([i]));
    }
    for name in ["payer", "by", "phase", "amount", "claim"] {
        let mut row = expected.clone();
        row.as_object_mut().unwrap().remove(name);
        assert_eq!(
            check(&mut agent, json!([true, expected, row])),
            json!([null])
        );
        assert_eq!(
            check(&mut agent, json!([true, row, observed])),
            json!([null])
        );
    }
    for (field, v) in [
        ("isError", json!(true)),
        ("error", json!(null)),
        ("amount", json!("100")),
        ("by", json!("")),
    ] {
        let mut row = observed.clone();
        row[field] = v;
        assert_eq!(
            check(&mut agent, json!([true, expected, row])),
            json!([null])
        );
    }
    for market in [json!(1), json!("true"), Value::Null, json!(false)] {
        assert_eq!(
            check(&mut agent, json!([market, expected, observed])),
            json!([null])
        );
    }
    for (key, value) in [
        ("revision", json!("latest")),
        ("next_index", json!(2)),
        ("items", json!([observed])),
        ("error", json!("stale")),
    ] {
        let mut malformed = page.clone();
        malformed[key] = value;
        assert_eq!(
            check(
                &mut agent,
                json!([true, [expected, expected, other], malformed])
            ),
            json!([null, null, null])
        );
    }
    for (key, val) in [
        ("claim", json!("demand-xx")),
        ("by", json!("pool")),
        ("payer", json!("a/b")),
        ("amount", json!(1)),
        ("amount", json!(1_000_000_001)),
        ("phase", json!("paid")),
        ("review_id", json!("other")),
    ] {
        let mut altered = expected.clone();
        altered[key] = val;
        assert_eq!(
            check(&mut agent, json!([true, altered, altered])),
            json!([null])
        );
    }
    let batch = vec![expected.clone(); 256];
    assert_eq!(
        check(
            &mut agent,
            json!([true,batch,{"revision":revision,"items":batch}])
        ),
        json!(vec![0; 256])
    );
    for rows in [vec![], vec![expected; 257]] {
        let args = json!(["run", "recover_reward", [true, rows, page]]);
        let fault = drive(&mut agent, json!([63, args]));
        assert_eq!(fault[1]["fault"], "limit");
        assert!(fault[1].get("data").is_none());
    }
}
