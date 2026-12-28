#[test]
fn resume_is_a_pair_of_reads_derived_from_exact_prepared_bytes() {
    let mut a = fresh();
    let node = all(&mut a, json!(["show", "event_resume"]));
    let host = all(&mut a, json!(["show", node[1]["host"]]));
    let costs = all(&mut a, json!(["show", host[1]["costs"]]));
    let abi: Value = serde_json::from_str(include_str!("../../bridge/protocol.json")).unwrap();
    let spec = &abi["matched"]["event_resume"];
    assert_eq!(node[1]["wire"], spec["compile"]);
    assert_eq!(node[1]["out"], spec["output"]);
    assert_eq!(host[1], spec["host"]);
    assert_eq!(host[2], spec["limits"]);
    assert_eq!(costs[1], spec["costs"]);
    assert_eq!(costs[1]["probe"], json!([13, 99]));
    for k in ["host", "pick"] {
        assert!(abi["argv"].as_array().unwrap().contains(&spec[k]["argv"]));
        assert_eq!(spec[k]["read_only"], true);
        assert_eq!(spec[k]["retry"], false);
        assert_eq!(spec[k]["ack"], false);
    }
    let mut r = node[2]["example"].clone();
    let old = all(&mut a, json!(["show", "event_recovery"]))[2]["example"].clone();
    for (q, expected) in [(r[4].clone(), json!(10)), (old[4].clone(), Value::Null)] {
        r[4] = q.clone();
        r[5] = json!(256);
        let result = a.request(&r).unwrap();
        let task = a.tool(&json!({"call":"task","args":["run",node[1]["task"],&r.as_array().unwrap()[2..]],"tokens":1024,"remaining":4096}));
        assert_eq!(task["data"], json!([result]));
        let prepared = a.prepare_commit(&q).unwrap();
        let approved = hex::decode(r[3].as_str().unwrap())
            .unwrap()
            .try_into()
            .unwrap();
        assert_eq!(prepared.resume(0, &approved, 256).unwrap(), result);
        assert_eq!(result[2], a.request(&json!([64, 117, 0, r[3], q])).unwrap());
        let selector = if q[1] == 128 {
            json!([128, q[6]])
        } else {
            json!([q[6], q[7]])
        };
        assert_eq!(
            result[3],
            a.request(&json!([64, 120, result[2], selector, 256]))
                .unwrap()
        );
        assert_eq!(result[4], expected);
        assert_eq!(result[5], false);
        let frame = hex::decode(result[3][4].as_str().unwrap()).unwrap();
        assert_eq!(frame[0], 120);
        assert!(!frame.windows(7).any(|p| p == b"deposit"));
        r[5] = json!(2 * frame.len() - 1);
        let bounded = a.request(&r).unwrap();
        assert!(bounded[3][4].is_null());
        assert_eq!(bounded[2], result[2]);
        r[5] = json!(2 * frame.len());
        assert_eq!(a.request(&r).unwrap(), result);
        for (index, invalid) in [
            (2, json!(1 << 26)),
            (3, json!("0".repeat(64))),
            (5, json!(-1)),
        ] {
            let mut bad = r.clone();
            bad[index] = invalid;
            assert!(a.request(&bad).is_err());
        }
        r[4][q.as_array().unwrap().len() - 1] = json!(1);
        assert!(a.request(&r).is_err());
    }
}

#[test]
fn resume_accounts_all_positions_including_interned_and_unselected_maps() {
    let mut a = fresh();
    let node = all(&mut a, json!(["show", "event_resume"]));
    let mut q = node[2]["example"].clone();
    q[4][6] = json!([[0, 32768, 0, 1024]]);
    q[5] = json!(16384);
    let r = a.request(&q).unwrap();
    assert_eq!(r[4], 33554432);
    assert_eq!(r[3][3][3], json!([0, 32767]));
    assert_eq!(r[3][3][4], 27);
    assert_eq!(hex::decode(r[3][4].as_str().unwrap()).unwrap()[14],130);
    q[2] = r[2][3][2][0][1].clone();
    let next = a.request(&q).unwrap();
    let joined = a.request(&json!([64, 117, [r[2], next[2]]])).unwrap();
    let select = json!([128, q[4][6]]);
    for bad in [
        json!([64, 120, joined, select, 0]),
        json!([64, 121, joined, select, [-1], 0]),
        json!([64, 120, joined, [select, [1, [[0, 0, 1, 1]]]], 0]),
    ] {
        assert_eq!(a.request(&bad).unwrap_err().0, 4);
    }
}

#[test]
fn irreducible_windows_still_page_the_verified_full_frame() {
    let mut a = fresh();
    let node = all(&mut a, json!(["show", "event_resume"]));
    let mut q = node[2]["example"].clone();
    q[4][6] = json!([[0,1],[1,2]].repeat(512));
    q[5] = json!(16384);
    let r = a.request(&q).unwrap();
    assert_eq!(r[3][3][4], 4115);
    let mut part = a.tool(&json!({"call":"task","args":["run",node[1]["task"],&q.as_array().unwrap()[2..]],"tokens":1024,"remaining":32768}));
    assert_eq!(part["next"]["at"], 0);
    let mut body = String::new();
    while let Some(mut cursor) = part.get("next").cloned() {
        assert_eq!(cursor["at"], body.len());
        cursor["tokens"] = json!(1024);
        part = a.tool(&cursor);
        let bytes = part["part"].as_str().unwrap();
        assert!(!bytes.is_empty() && bytes.len() <= 1024);
        body.push_str(bytes);
        assert!(body.len() <= 32768);
    }
    assert_eq!(serde_json::from_str::<Value>(&body).unwrap(), r);
}
