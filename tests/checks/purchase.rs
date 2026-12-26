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
    let open = include_bytes!("../../fixtures/buyer-open-25.bin");
    let config: Value =
        serde_json::from_str(include_str!("../../ecosystem/equivalence/current.json")).unwrap();
    let receipts: Value =
        serde_json::from_str(include_str!("../../src/checks/confirmation.json")).unwrap();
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
