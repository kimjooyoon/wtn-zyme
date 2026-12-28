#[test]
fn commit_windows_examples_compile_bind_and_recover_without_authority() {
    let mut a = fresh();
    let plan = all(&mut a, json!(["show", "commit_windows"]));
    let host = all(&mut a, json!(["show", plan[1]["host"]]));
    let costs = all(&mut a, json!(["show", host[2]["costs"]]));
    let recovery = all(&mut a, json!(["show", "event_recovery"]));
    let abi: Value = serde_json::from_str(include_str!("../../../bridge/protocol.json")).unwrap();
    let spec = &abi["matched"]["event_windows"];
    assert_eq!(host[0][2], "needs_bridge");
    assert_eq!(host[1]["compile"], plan[0][0]);
    assert_eq!(host[1]["argv"], spec["argv"]);
    assert_eq!(host[2]["max"], spec["max"]);
    assert_eq!(host[1]["out"], spec["stdout"]);
    assert!(abi["argv"].as_array().unwrap().contains(&spec["argv"]));
    assert_eq!(spec["compile"], plan[1]["wire"]);
    assert_eq!(spec["out"], plan[1]["out"]);
    assert_eq!(spec["ranges"], plan[1]["ranges"]);
    assert_eq!(costs[1]["query"], spec["query"][0]);
    assert_eq!(costs[1]["probe"], json!([13, 98]));
    assert_eq!(
        costs[1]["pairs"],
        json!(["work", ["pairs", "event_windows", "holdout", 0]])
    );
    assert_eq!(recovery[1]["also"], json!([128, 1750]));
    assert_eq!(abi["matched"]["event_recovery"]["also"], plan[3]["ticket"]);
    let mut q = plan[2]["example"].clone();
    let mut seals = vec![];
    for (ranges, info, pos, visits) in [
        (q[6].clone(), json!([127, 3, 0, 8, 1152]), 12, 9),
        (
            json!([[0, 64, 64, 8]]),
            json!([126, 8, 0, 511, 3072]),
            512,
            512,
        ),
    ] {
        q[6] = ranges;
        let r = a.request(&q).unwrap();
        assert_eq!(r[1][0], 128);
        assert_eq!(r[2][2], pos);
        assert_eq!(r[2][3], visits);
        assert_eq!(r[2][5], info);
        assert!(r[3].is_null());
        assert_eq!(r[4], false);
        let task = a.tool(&json!({"call":"task","args":["run",plan[3]["task"],&q.as_array().unwrap()[2..]],"tokens":512,"remaining":4096}));
        assert_eq!(task["data"], json!([r]));
        let mut seal = [0; 32];
        hex::decode_to_slice(r[1][3].as_str().unwrap(), &mut seal).unwrap();
        let prepared = a.prepare_commit(&q).unwrap();
        let digest = &recovery[2]["example"][3];
        let ticket = a.request(&json!([64, 117, 0, digest, q])).unwrap();
        assert_eq!(ticket[3][2][0][3], r[1][3]);
        assert_eq!(ticket[4], false);
        let bytes = prepared
            .release(&seal, r[2][4].as_u64().unwrap() as usize)
            .unwrap();
        assert_eq!(bytes[0], 128);
        assert_eq!(json!(bytes[4]), info[0]);
        let mut inline = q.clone();
        inline[7] = json!(bytes.len() * 2);
        assert_eq!(a.request(&inline).unwrap()[3], hex::encode(bytes));
        assert!(a.request(&json!([64, 117, 0, digest, inline])).is_err());
        assert!(a.request(&json!([64, 117, 0, "0".repeat(64), q])).is_err());
        seals.push(seal);
    }
    assert_ne!(seals[0], seals[1]);
    for bad in [json!([]), json!([[65535, 2]]), json!([[0, 1, 0, 1025]])] {
        q[6] = bad;
        assert!(a.prepare_commit(&q).is_err());
    }
}
