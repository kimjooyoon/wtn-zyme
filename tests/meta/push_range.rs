#[test]
fn push_range_is_a_check_not_authority_and_selects_no_build() {
    let mut a = Agent::open(None).unwrap();
    let (base, head, mid) = ("1".repeat(40), "2".repeat(40), "3".repeat(40));
    let mut keys = vec![];
    let mut req = json!({"call":"find","args":["show","wtn-zyme#push_range"]});
    loop {
        req["tokens"] = json!(512);
        req["remaining"] = json!(8192);
        let r = a.tool(&req);
        keys.extend_from_slice(r["data"].as_array().unwrap());
        if r["next"].is_null() {
            break;
        }
        req = r["next"].clone();
    }
    let v = a.request(&keys[2]["example"]).unwrap();
    assert_eq!(v[4], 2);
    assert_eq!(v[6], false);
    assert_eq!(keys[1]["query"], json!(["work", "push_range"]));
    assert_eq!(keys[2]["authority"], json!([]));
    let init = json!([55, 8, [base, head], [[head, mid], [mid, base]]]);
    let r = a.request(&init).unwrap();
    assert_eq!(
        &r.as_array().unwrap()[..5],
        json!([55, 8, base, head, 2]).as_array().unwrap()
    );
    let changed = "4".repeat(40);
    assert_ne!(
        a.request(&json!([
            55,
            8,
            [base, head],
            [[head, changed], [changed, base]]
        ]))
        .unwrap()[5],
        r[5]
    );
    for invalid in [
        json!([[head, mid]]),
        json!([[head, mid], [head, base]]),
        json!([[head, base, mid]]),
        json!([[head, mid], [mid, head], [head, base]]),
    ] {
        assert!(a.request(&json!([55, 8, [base, head], invalid])).is_err());
    }
    for profile in [2, 3] {
        let plan = a.request(&json!([30, profile])).unwrap();
        let jobs = &a.request(&plan).unwrap()[3]["jobs"];
        for id in ["z0", "l0"] {
            let (at, step) = jobs[id]["steps"]
                .as_array()
                .unwrap()
                .iter()
                .enumerate()
                .find(|(_, s)| s["run"] == "sh ci/queue.sh")
                .unwrap();
            assert_eq!(step["timeout-minutes"], 20);
            assert_eq!(jobs[id]["timeout-minutes"], 25);
            let env = &step["env"];
            assert_eq!(env["ZYME_QUEUE_STAGE"], "prepare");
            let expected = [
                ("audit", 2),
                ("frames", 4),
                ("compiler", 5),
                ("feedback", 2),
                ("matrix", 2),
                ("protocol", 2),
                ("route", 3),
                ("cost", 4),
                ("graph", 20),
                ("checkpoint", 4),
                ("fixtures", 3),
                ("trial", 2),
                ("suite", 5),
            ];
            assert_eq!(
                jobs[id]["steps"][at + 1 + expected.len()]["name"],
                "relations"
            );
            for (i, (phase, minutes)) in expected.into_iter().enumerate() {
                let next = &jobs[id]["steps"][at + 1 + i];
                assert_eq!(next["name"], format!("queue.{phase}"));
                assert_eq!(next["run"], format!("sh ci/queue.sh {phase}"));
                assert!(next["continue-on-error"].is_null());
                if phase == "cost" {
                    assert_eq!(next["if"], "github.ref == 'refs/heads/native/check'");
                } else {
                    assert!(next["if"].is_null());
                }
                assert!(next["env"]["ZYME_QUEUE_STAGE"].is_null());
                for k in ["ZYME_BEFORE", "ZYME_DEPTH", "ZYME_ORIGINAL"] {
                    assert_eq!(next["env"][k], env[k]);
                }
                assert_eq!(next["timeout-minutes"], minutes);
                if phase == "graph" {
                    assert_eq!(next["env"]["RUST_TEST_THREADS"], "2");
                }
            }
            assert_eq!(env["ZYME_BEFORE"], "${{ github.event.before }}");
            assert_eq!(env["ZYME_DEPTH"], (wtn_zyme::span::MAX + 1).to_string());
            assert_eq!(env["ZYME_ORIGINAL"], "${{ needs.host.outputs.original }}");
        }
    }
}
