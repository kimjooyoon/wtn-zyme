use super::{Channel, file, host::*, judge::sha, score::num};
use serde_json::{Value, json};
use std::{collections::BTreeSet, fmt::Write, fs};

fn code(v: &Value, error: i32) {
    assert_eq!(v[0], -1);
    assert_eq!(v[1], error);
}
pub(super) fn loopback() -> Value {
    let mut spec = file("streams/2.json");
    spec[4] = json!(0);
    let inputs: Vec<_> = (0..256u64).map(|i| [i % 4, 1 + i * 11 % 37]).collect();
    let stage = Stage::new();
    let source = stage.dir("reference");
    let target = stage.dir("candidate");
    for p in [&source, &target] {
        add(p, b"deposit a0 41\ndeposit a3 20\n");
    }
    let mut earned = 0;
    let mut total = 0;
    let mut calls = 0;
    let mut receipts = Vec::new();
    for [who, base] in &inputs {
        let n = base + earned % 17;
        total += n;
        add(&source, format!("deposit a{who} {n}\n").as_bytes());
        let state = decode(&snapshot(&source, format!("balance a{who}\n").as_bytes()));
        calls += 2;
        earned = num(&state["has"]);
        receipts.push([1, 0, earned, 0, 0, 0, 0, 0, 0, 0, 0]);
    }
    let original = history(&target);
    let mut c = session(&target, ALL);
    let rev = c.call(&json!([0]))[1].clone();
    let frame = json!([41, 3, rev, spec, inputs]);
    let result = c.call(&frame);
    assert_eq!(result[0], 41);
    assert_eq!(result[1][0], 3);
    assert_eq!(
        &result[1].as_array().unwrap()[4..],
        &[json!(total), json!(inputs.len()), json!(receipts)]
    );
    assert_eq!(
        &result.as_array().unwrap()[2..],
        &[
            json!([inputs.len()]),
            json!(receipts.last().unwrap()),
            json!(inputs.len()),
            json!(inputs.len())
        ]
    );
    assert_eq!(c.call(&frame), json!([-1, 19, 0]));
    c.finish();
    check_bytes(&history(&source), &history(&target));
    let mut one = ALL;
    one[9] = 1;
    let mut cost = ALL;
    cost[7..].copy_from_slice(&[4, 500, 500]);
    let mut actor = ALL;
    actor[..3].copy_from_slice(&[4, 0, 0]);
    for scope in [one, cost, actor] {
        fs::write(target.join("market.deals"), &original).unwrap();
        let mut c = session(&target, scope);
        code(&c.call(&frame), 18);
        c.finish();
        assert_eq!(history(&target), original);
    }
    let mut c = session(&target, ALL);
    let r = c.call(&json!([41, 1, rev, spec, inputs]));
    assert_eq!(r[1].as_array().unwrap().last().unwrap(), &json!(receipts));
    assert_eq!(history(&target), original);
    code(
        &c.call(&json!([41, 3, rev, spec, [[1, 3], [1, u64::MAX]]])),
        7,
    );
    c.finish();
    assert_eq!(history(&target), original);
    json!([
        inputs.len(),
        calls,
        2,
        calls as f64 / 2.,
        calls >= 200,
        line(&frame).len(),
        line(&result).len(),
        total
    ])
}

pub(super) fn stream(c: &mut Channel) -> Value {
    let program = file("streams/4.json");
    let schema = c.call(&json!([44]))[1].clone();
    let reply = c.call(&json!([45, program]));
    let key = &reply[1];
    let graph = reply[2][1].as_array().unwrap();
    let roots = reply[2][2].as_array().unwrap();
    assert_eq!(reply[2][0], json!([1, 1, 0]));
    assert_eq!(graph.len(), program[1].as_array().unwrap().len());
    let params = json!([[97], [98], 10]);
    let out = c.call(&json!([46, key, program, params]));
    let body: Vec<u8> = serde_json::from_value(out[1].clone()).unwrap();
    let offsets = out[2].as_array().unwrap();
    assert_eq!(offsets.len(), roots.len());
    let mut prior = Value::Null;
    let mut pos = 0;
    let mut ops = BTreeSet::new();
    for (offset, root) in offsets.iter().zip(roots) {
        let [id, start, n]: [usize; 3] = serde_json::from_value(offset.clone()).unwrap();
        assert_eq!(*root, id);
        assert_eq!(start, pos);
        pos += n;
        let stmt = body[start..pos].strip_suffix(b"\n").unwrap();
        let node = &graph[id][2];
        let op = num(&node[0]) as usize;
        ops.insert(op);
        assert_eq!(node[1], schema[op][2]);
        assert_eq!(node[2], prior);
        assert_eq!(
            schema[op][1],
            json!(stmt.split(|&b| b == b' ').next().unwrap())
        );
        prior = root.clone();
    }
    assert_eq!(ops, (0..19).collect());
    assert_eq!(pos, body.len());
    for (bad, fault) in [
        (json!([46, "0", program, params]), 31),
        (json!([46, key, program, [[10], [98], 10]]), 27),
        (json!([46, key, program, [[97], [98], 1u64 << 63]]), 7),
        (json!([45, [1, [[0, 0, 7], [5, 12, [0]]]]]), 26),
        (json!([45, [1, [[0, 0, 7], [5, 17, []]]]]), 23),
        (json!([45, [1, [[0, 1, [35]], [5, 12, [0]]]]]), 27),
    ] {
        code(&c.call(&bad), fault);
    }
    let stage = Stage::new();
    let root = stage.dir("wtn");
    add(&root, &body);
    check_bytes(&history(&root), &body);
    let r = lines(&snapshot(&root, b"audit\nbalance a\nbalance b\n"));
    assert!(r[0]["adds_up"] == true && r[0]["issued"] == 20020);
    json!([
        key,
        schema.as_array().unwrap().len(),
        roots.len(),
        body.len(),
        r[0],
        [r[1]["has"], r[2]["has"]]
    ])
}

pub(super) fn activate() -> Value {
    let inputs: Vec<_> = (0..1024u64).map(|i| [i % 16, 1 + i % 19]).collect();
    let mut c = Channel::new(zyme().arg("14"));
    let reference = json!([1, 0, [], [[10, 0], [10, 1], [37, 0, 1], [48, 2]]]);
    let learned = c.call(&json!([
        48,
        reference,
        [[0, 3], [4, 0]],
        [],
        [32, 37],
        4096
    ]));
    assert!(learned[0] == 48 && learned[1] == 1 && !learned[2][0][1].is_null());
    let first = &learned[3];
    let twice = json!([
        1,
        0,
        [first[2]],
        [[10, 0], [10, 1], [12, 0, 0, 1], [32, 2, 2], [48, 3]]
    ]);
    let proposal = json!([
        1,
        [1, 1],
        1,
        0,
        [first[2]],
        [[12, 0, 1, 0], [1, 2], [34, 2, 3]],
        [[[1, 4], [], 8]]
    ]);
    let next = c.call(&json!([47, twice, proposal]));
    assert!(next[0] == 47 && next[1] == 1);
    let mut spec = file("streams/2.json");
    spec[4] = json!(0);
    spec[5][2] = json!([next[2]]);
    spec[5][3][9] = json!([12, 0, 1, 8]);
    let response = c.call(&json!([39, spec]));
    assert_eq!(response[0], 39);
    let key = &response[1];
    let frame = json!([49, key, response[2], [[reference, first], [twice, next]]]);
    let pin = sha(&serde_json::to_vec(&frame).unwrap());
    let req = json!([40, key, response[2], 6, inputs]);
    let missing = json!([49, key, response[2], []]);
    code(&c.call(&missing), 28);
    let expected = c.call(&req);
    assert_eq!(expected[0], 41);
    c.finish();
    let mut c = Channel::new(zyme().arg("14"));
    code(&c.call(&req), 28);
    code(&c.call(&missing), 28);
    let mut altered = frame.clone();
    altered[3][1][1][3] = json!("0".repeat(64));
    assert_eq!(c.call(&altered), json!([-1, 31, 1]));
    assert_eq!(c.call(&json!([25])), json!([25, 16]));
    code(&c.call(&req), 28);
    assert_eq!(c.call(&frame), json!([49, key, pin]));
    assert_eq!(c.call(&json!([25])), json!([25, 18]));
    assert_eq!(c.call(&req), expected);
    c.finish();
    let mut balances = [0u64; 16];
    let mut last = 0;
    let mut events = String::new();
    let mut rows = vec![];
    for (i, &[who, base]) in inputs.iter().enumerate() {
        let n = 2 * base.max(last % 17);
        balances[who as usize] += n;
        last = balances[who as usize];
        writeln!(events, "deposit a{who} {n}").unwrap();
        let row = [1, 0, last, 0, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(expected[5][i], json!([i, [2, who, 0, n], row]));
        rows.push(row);
    }
    let issued = balances.iter().sum::<u64>();
    let stage = Stage::new();
    let target = stage.dir("receiver");
    let source = stage.dir("wtn");
    add(&source, events.as_bytes());
    let mut c = Channel::new(host(&target, 10).arg(&pin).args(ALL.map(|v| v.to_string())));
    let rev = empty();
    let apply = json!([40, 3, rev, key, inputs]);
    assert_eq!(c.call(&json!([0]))[1], json!(rev));
    assert_eq!(c.call(&apply), json!([-1, 18, 0]));
    assert_eq!(c.call(&missing), json!([-1, 31, 0]));
    assert_eq!(c.call(&frame), json!([49, key, pin]));
    for bad in [
        json!([3, rev, [[2, 0, 0, 1]]]),
        json!([41, 3, rev, [], inputs]),
        json!([40, 3, rev, "0".repeat(64), inputs]),
    ] {
        assert_eq!(c.call(&bad), json!([-1, 18, 0]));
    }
    code(
        &c.call(&json!([40, 3, rev, key, [[1, 5], [2, 1u64 << 63]]])),
        7,
    );
    let preview = c.call(&json!([40, 1, rev, key, inputs]));
    assert_eq!(preview[1][1], json!(rev));
    assert!(history(&target).is_empty());
    let result = c.call(&apply);
    for r in [&preview, &result] {
        assert_eq!(r[0], 41);
        assert_eq!(
            r.as_array().unwrap()[2..],
            expected.as_array().unwrap()[1..5]
        );
        assert_eq!(
            r[1].as_array().unwrap()[4..],
            [json!(issued), json!(inputs.len()), json!(rows)]
        );
    }
    assert_eq!(c.call(&apply), json!([-1, 19, 0]));
    c.finish();
    check_bytes(&history(&source), &history(&target));
    assert_eq!(
        result[1][1],
        json!(hex::decode(sha(events.as_bytes())).unwrap())
    );
    let audit = decode(&snapshot(&target, b"audit\n"));
    assert!(audit["adds_up"] == true && audit["issued"] == issued);
    json!([pin, frame, result[1][1], inputs.len(), issued, audit])
}
