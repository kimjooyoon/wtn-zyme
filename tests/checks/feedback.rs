#[test]
fn new_sessions_can_recover_only_the_pinned_read_or_retain() {
    let receipts: Value =
        serde_json::from_str(include_str!("../../src/checks/confirmation.json")).unwrap();
    let batch = &receipts
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["batch"][2][3] == json!([25]))
        .unwrap()["batch"][4][0];
    let opening = hex::encode(include_bytes!("../../fixtures/buyer-open-25.bin"));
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
    let pinned: Value =
        serde_json::from_str(include_str!("../../src/checks/approved.json")).unwrap();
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
