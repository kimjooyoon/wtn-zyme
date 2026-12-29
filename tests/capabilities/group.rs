use super::*;

fn bytes(v: &Value) -> Vec<u8> {
    serde_json::to_vec(v).unwrap()
}

fn group(a: &mut Agent, pages: &[Value]) -> Value {
    let mut source = json!([64, 119, pages, 0, 0]);
    let probe = a.request(&source).unwrap();
    let (program, reply) = Agent::compile_preview_group(pages).unwrap();
    let digest = |s: &[u8]| hex::encode(Sha256::digest(s));
    assert_eq!(
        probe,
        json!([
            64,
            119,
            [pages.len(), program.len(), reply.len()],
            [digest(&program), digest(&reply)],
            null,
            false
        ])
    );
    source[3] = program.len().into();
    source[4] = reply.len().into();
    let prepared = a.request(&source).unwrap();
    let frame = prepared[4].clone();
    assert_eq!(bytes(&frame), program);
    assert_eq!(frame[6], reply.len());
    for j in [3, 4] {
        let mut q = source.clone();
        q[j] = (q[j].as_u64().unwrap() - 1).into();
        assert_eq!(a.request(&q).unwrap(), probe);
    }
    let outputs = pages
        .iter()
        .map(|p| a.request(&json!([71, p])).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(bytes(&json!([64, 118, outputs])), reply);
    assert_eq!(bytes(&a.request(&frame).unwrap()), reply);
    let stream = Agent::stream_columns(&program).unwrap();
    assert_eq!(stream, reply);
    assert_eq!(stream.capacity(), stream.len());
    let mut tail = program;
    tail.extend_from_slice(b"\n[]");
    assert!(Agent::stream_columns(&tail).is_none());
    frame
}

fn page(n: usize) -> Value {
    let jobs: Vec<_> = (0..n)
        .map(|i| {
            let x = [1, i + 1, 1, 1];
            let y = [1, (i + 1) % n + 1, 1, 1];
            json!(["reader_reset", [x, y]])
        })
        .collect();
    json!(jobs)
}

#[test]
fn one_shared_bank_preserves_page_identity_and_uses_typed_graph_examples() {
    let mut a = fresh();
    let doc = all(&mut a, json!(["show", "preview_group_plan"]));
    let plan = &doc[2]["example"];
    let program = a.request(plan).unwrap();
    let frame = group(&mut a, plan[2].as_array().unwrap());
    assert_eq!(frame, program[4]);
    assert_eq!(frame[3], 2);
    assert_eq!(frame[1], 118);
    let exec = all(&mut a, json!(["show", doc[1]["batch"]]));
    assert_eq!(exec[1]["dispatch"], false);
    assert_eq!(exec[1]["authority"], json!([]));
    let costs = all(&mut a, json!(["show", exec[1]["costs"]]));
    assert_eq!(costs[1]["query"], json!(["work", "preview_group"]));
    let reply = a.request(&frame).unwrap();
    assert_ne!(reply[2][0], reply[2][1]);
    for p in reply[2].as_array().unwrap() {
        assert_eq!(p[1], 1);
    }
}

#[test]
fn lifetime_across_distinct_steps_and_integer_width_boundaries() {
    let mut a = fresh();
    for n in [1, 9, 10, 99, 100, 255, 256, 257, 512] {
        let rows = page(n);
        let mut other = rows.clone();
        for r in other.as_array_mut().unwrap() {
            r[0] = "use_match".into();
        }
        let frame = group(&mut a, &[rows.clone(), other, rows]);
        assert_eq!(frame[3], n);
        assert_eq!(
            frame[4].as_str().unwrap().len(),
            n * 3 * 2 * if n <= 256 { 2 } else { 4 }
        );
    }
}

#[test]
fn every_page_honors_limits_and_a_late_error_releases_no_output() {
    let mut a = fresh();
    let rows = page(2);
    let frame = group(&mut a, &[rows.clone(), rows.clone()]);
    for (i, wrong) in [
        (2, json!("0c0002000c000200")),
        (2, json!("1203020012030000")),
        (2, json!("12030200")),
        (2, json!("1203020012030100")),
        (3, json!(1)),
        (4, json!("0100000100010100")),
        (4, json!("000101000001010A")),
        (4, json!("0001010000010102")),
        (4, json!("00010100000101")),
        (5, json!([frame[5][0], frame[5][0]])),
        (5, json!([frame[5][0], frame[5][1], 1])),
        (5, json!([frame[5][0],{"2":0}])),
        (6, json!(frame[6].as_u64().unwrap() - 1)),
        (6, json!(262145)),
    ] {
        let mut bad = frame.clone();
        bad[i] = wrong;
        assert!(a.request(&bad).is_err(), "{i} {bad}");
        assert!(Agent::stream_columns(&bytes(&bad)).is_none());
    }
    let mixed = json!([rows[0], ["use_match", rows[1][1]]]);
    for tail in [
        json!([]),
        mixed,
        json!([["add", [1, 2]]]),
        json!([["reader_reset", [1]]]),
        page(513),
    ] {
        assert!(Agent::compile_preview_group(&[rows.clone(), tail]).is_err());
    }
    for n in [0, 1, 17] {
        assert!(Agent::compile_preview_group(&vec![rows.clone(); n]).is_err());
    }
    assert!(Agent::compile_preview_group(&vec![page(257); 16]).is_err());
}

#[path = "preview.rs"]
mod preview;

#[path = "cover.rs"]
mod cover;
