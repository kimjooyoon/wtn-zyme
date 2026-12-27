use super::*;

fn wire(v: &Value) -> Vec<u8> {
    serde_json::to_vec(v).unwrap()
}

#[test]
fn graph_selects_executable_indexed_preview_without_extra_authority() {
    let mut agent = fresh();
    let rows = all(&mut agent, json!(["show", "indexed_plan"]));
    let lookup = all(&mut agent, json!(["show", rows[1]["batch"]]));
    assert_eq!(lookup[1]["authority"], json!([]));
    let costs = all(&mut agent, json!(["show", rows[1]["costs"]]));
    assert_eq!(costs[1]["query"], json!(["work", "resident"]));
    let heap = all(&mut agent, json!(["show", rows[1]["heap"]]));
    assert_eq!(heap[1]["query"], json!(["work", "heap"]));
    assert_eq!(heap[1]["time_and_rss"], rows[1]["costs"]);
    assert_eq!(
        (heap[1]["promote"].as_bool(), heap[1]["rss"].as_bool()),
        (Some(false), Some(false))
    );
    let request = &rows[2]["example"];
    let plan = agent.request(request).unwrap();
    assert_eq!(plan[3][1], 109);
    assert_eq!(plan[4], false);
    assert_eq!(
        agent.request(&plan[3]).unwrap(),
        agent.request(&json!([71, request[2]])).unwrap()
    );
}

fn equivalent(input: &Value) -> Value {
    let mut a = fresh();
    let original = json!([71, input]);
    let old = Agent::pack_columns(input, usize::MAX).unwrap();
    let plan = Agent::pack_indexed(input, usize::MAX).unwrap();
    let v = &plan[3];
    let bytes = wire(v);
    let spec = &plan[2];
    assert_eq!(spec[2], wire(&original).len());
    assert_eq!(spec[3], wire(&Agent::column_frame(input).unwrap()).len());
    assert!(bytes.len() <= wire(&old[3]).len());
    assert_eq!(
        a.request(&json!([64, 110, input, bytes.len()])).unwrap(),
        plan
    );
    assert!(Agent::pack_indexed(input, bytes.len() - 1).unwrap()[3].is_null());
    let expect = Agent::stream_bundle(&wire(&original)).unwrap();
    assert_eq!(wire(&a.request(v).unwrap()), expect);
    assert_eq!(
        Agent::stream_bundle(&bytes)
            .or_else(|| Agent::stream_columns(&bytes))
            .unwrap(),
        expect
    );
    assert_eq!(plan[4], false);
    plan
}

#[test]
fn every_dictionary_index_has_one_origin_and_repeated_rows_preserve_distinct_count() {
    for unique in [1, 2, 5, 127, 255, 256, 257, 511, 512] {
        let rows = (0..512)
            .map(|i| {
                let s = [1, 1 + (i % unique), 1, 1];
                let t = [1, 1 + ((i + 1) % unique), 1, 1];
                json!(["reader_reset", [s, t]])
            })
            .collect::<Vec<_>>();
        let p = equivalent(&json!(rows));
        let q = &p[3];
        if unique == 1 {
            assert_eq!(q[1], 106);
            continue;
        }
        assert_eq!(q[1], 109, "unique {unique}");
        assert_eq!(p[2][4], wire(q).len());
        assert_eq!(q[5].as_array().unwrap().len(), unique);
        assert_eq!(
            q[4].as_str().unwrap().len(),
            if unique > 256 { 4096 } else { 2048 }
        );
        let mut a = fresh();
        assert_eq!(a.request(q).unwrap()[1], unique);
    }
    equivalent(&json!([["reader_scope", [[1, 1, 2, 1]]]]));
}

#[test]
fn indexed_faults_do_not_leak_partial_answers_or_bypass_budgets() {
    let mut agent = fresh();
    let a = [1, 2, 3, 4];
    let b = [1, 2, 4, 4];
    let mut frame = json!([64, 109, 780, 2, "000100", [a, b], 262144]);
    let live = Agent::stream_columns(&wire(&frame)).unwrap();
    frame[6] = live.len().into();
    assert_eq!(Agent::stream_columns(&wire(&frame)).unwrap(), live);
    let mut trailing = wire(&frame);
    trailing.push(b'0');
    assert!(Agent::stream_columns(&trailing).is_none());
    for (col, bad) in [
        (2, json!(0)),
        (2, json!("reader_scope")),
        (3, json!(1)),
        (3, json!(3)),
        (3, json!(8193)),
        (5, json!([a, a])),
        (5, json!([a,{"2":[1]}])),
        (5, json!([a, 3])),
        (5, json!([a, b, [1, 2, 5, 4]])),
        (5, json!([])),
        (4, json!("0100")),
        (4, json!("0002")),
        (4, json!("000")),
        (4, json!("0000")),
        (4, json!("00FF")),
        (4, json!("000g")),
        (4, json!("")),
        (4, json!("0001".repeat(257))),
        (6, json!(live.len() - 1)),
        (6, json!(262145)),
    ] {
        let mut bad_frame = frame.clone();
        bad_frame[col] = bad;
        assert!(Agent::stream_columns(&wire(&bad_frame)).is_none());
        assert!(agent.request(&bad_frame).is_err());
    }
    for rows in [
        json!([]),
        json!([["reader_scope",[{"2":[1]}]]]),
        json!([["save_review", [null, 1]]]),
        json!([["reader_scope", [a]], ["reader_reset", [a, b]]]),
        json!(vec![json!(["reader_scope", [a]]); 513]),
    ] {
        assert!(Agent::pack_indexed(&rows, usize::MAX).is_err());
    }
}

#[test]
fn repeated_large_cell_cannot_expand_past_plain_input_limit() {
    let mask = [1, 1, 2, 1];
    let mut frame = json!([
        64,
        109,
        940,
        2,
        "0001",
        [mask, [["a", 1, "ff".repeat(4096), true]]],
        262144
    ]);
    assert!(Agent::stream_columns(&wire(&frame)).is_some());
    frame[4] = json!("0001".repeat(32));
    assert!(Agent::stream_columns(&wire(&frame)).is_none());
    assert!(fresh().request(&frame).is_err());
}

#[test]
fn borrowed_keys_and_reused_cells_preserve_wire_and_reject_mixed_duplicates() {
    let a = [1, 1, 1, 1];
    let b = [1, 2, 1, 1];
    let c = [1, 3, 1, 1];
    let rows = json!([
        ["reader_reset", [a, a]],
        ["reader_reset", [b, c]],
        ["reader_reset", [b, c]],
        ["reader_reset", [c, c]]
    ]);
    let frame = Agent::indexed_frame(&rows).unwrap();
    let expected = Agent::stream_bundle(&wire(&json!([71, rows]))).unwrap();
    let canonical = frame.to_string();
    for input in [
        canonical.clone(),
        canonical.replace("[1,2,1,1]", "[ 1, 2,1,1]"),
    ] {
        assert_eq!(Agent::stream_columns(input.as_bytes()).unwrap(), expected);
    }
    let bad = canonical.replace("[1,2,1,1]", "[ 1, 1,1,1]");
    assert_ne!(bad, canonical);
    assert!(Agent::stream_columns(bad.as_bytes()).is_none());
    assert!(
        fresh()
            .request(&serde_json::from_str(&bad).unwrap())
            .is_err()
    );
}
