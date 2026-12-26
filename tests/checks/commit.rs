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
    let job: Value = serde_json::from_str(include_str!("../../bridge/program.json")).unwrap();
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
