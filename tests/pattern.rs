use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use wtn_zyme::Agent;

fn deposit(n: u64) -> Value {
    json!([0, [2, [[1, 1], [1, 0], [5, 1, [0, 1]]]], [[97], n]])
}
fn verify(a: &mut Agent, g: &Value, q: Value) -> Value {
    let s = a.request(&json!([58, g])).unwrap();
    a.request(&json!([58, s[3], g, q])).unwrap()
}

#[test]
fn expanded_order_and_variable_offsets() {
    let mut a = Agent::open(None).unwrap();
    let p = json!([2, [[1, 1], [1, 0], [5, 1, [0, 1]], [5, 0, [0, 1]]]]);
    let args = json!([[98], 9000]);
    let r = a.request(&json!([45, p])).unwrap();
    let e = a.request(&json!([46, r[1], p, args])).unwrap();
    let block: Vec<u8> = serde_json::from_value(e[1].clone()).unwrap();
    assert_eq!(block, b"deposit b 9000\ngrant b 9000\n");
    let g = json!([
        deposit(1),
        [0, p, args],
        [1, 0, 1],
        [2, 2, 11],
        [3, 3, 2, 29],
        [1, 4, 2],
        [2, 5, 3]
    ]);
    let fields = [
        (0, 2, b"deposit a 1\n".as_slice()),
        (1, 2, b"deposit b 9000\n"),
        (1, 3, b"grant b 9000\n"),
    ];
    let mut expected = fields
        .iter()
        .cycle()
        .skip(2)
        .take(29)
        .copied()
        .collect::<Vec<_>>();
    expected.extend(fields);
    let expected = expected.repeat(3);
    let whole: Vec<_> = expected.iter().flat_map(|r| r.2.iter().copied()).collect();
    let spec = a.request(&json!([58, g])).unwrap();
    let table = a.request(&json!([44])).unwrap();
    let pin = hex::encode(Sha256::digest(
        serde_json::to_vec(&json!([1, table[1], [58, g]])).unwrap(),
    ));
    assert_eq!(spec, json!([58, expected.len(), whole.len(), pin]));
    let mut offset = 0;
    for (i, (leaf, node, data)) in expected.iter().enumerate() {
        assert_eq!(
            a.request(&json!([58, pin, g, [0, i, 0, 512]])).unwrap(),
            json!([58, [i, offset, data.len(), leaf, node], 0, data])
        );
        offset += data.len();
    }
    for start in 0..whole.len() {
        let len = 1 + (start * 137) % whole.len();
        let end = whole.len().min(start + len);
        let result = a.respond(Ok(json!([58, pin, g, [1, start, len]])));
        let target = json!([58, start, whole[start..end]]);
        assert_eq!(
            serde_json::to_vec(&result).unwrap(),
            serde_json::to_vec(&target).unwrap()
        );
        assert_eq!(
            rmp_serde::to_vec(&result).unwrap(),
            rmp_serde::to_vec(&target).unwrap()
        );
    }
    for (i, row) in g.as_array().unwrap().iter().enumerate() {
        let shape = verify(&mut a, &g, json!([2, i]));
        assert_eq!(shape[4], if row[0] == 0 { json!([0]) } else { row.clone() });
    }
}

#[test]
fn bounded_virtual_space_and_faults() {
    let mut a = Agent::open(None).unwrap();
    let leaf = deposit(1);
    let max = 1u64 << 40;
    let g = json!([leaf, [2, 0, max]]);
    let r = a.request(&json!([58, g])).unwrap();
    assert_eq!(r[1], max);
    assert_eq!(r[2], 12 * max);
    assert_eq!(
        a.request(&json!([58, r[3], g, [0, max - 1, 8, 4]]))
            .unwrap(),
        json!([58, [max - 1, (max - 1) * 12, 12, 0, 2], 8, b"a 1\n"])
    );
    assert_eq!(
        a.request(&json!([58, r[3], g, [1, 12 * max - 1, 9]]))
            .unwrap(),
        json!([58, 12 * max - 1, [10]])
    );
    for bad in [
        json!([0, max]),
        json!([0, 0, 12, 1]),
        json!([0, 0, 0, 513]),
        json!([1, 0, 1048577]),
        json!([1, 0, 0]),
        json!([1, u64::MAX, 1]),
        json!([2, 2]),
    ] {
        assert!(a.request(&json!([58, r[3], g, bad])).is_err());
    }
    for changed in [json!([deposit(2), [2, 0, max]]), json!([leaf, [2, 0, 7]])] {
        assert_eq!(a.request(&json!([58, r[3], changed, [0, 0]])), Err((31, 0)));
    }
    for bad in [
        json!([]),
        json!([leaf, leaf]),
        json!([[1, 0, 0]]),
        json!([leaf, [2, 0, 0]]),
        json!([leaf, [2, 0, max + 1]]),
        json!([leaf, [2, 0, u64::MAX]]),
        json!([leaf, [2, 0, max], [1, 1, 0]]),
        json!([leaf, [3, 0, 0, 0]]),
        json!([leaf, [3, 0, 1, 1]]),
        json!([leaf, [3, 0, 0, u64::MAX]]),
        json!([[0, [1, [[5, 17, []]]], []]]),
        json!([[0, [2, [[1, 1], [5, 12, [0]]]], [[234, 176, 128]]]]),
        json!([
            [0, [2, [[1, 3], [5, 7, [0]]]], [vec![255; 2048]]],
            [2, 0, max]
        ]),
    ] {
        assert!(a.request(&json!([58, bad])).is_err());
    }
    let mut graph = vec![leaf];
    for i in 0..63 {
        graph.push(json!([2, i, 1]));
    }
    assert_eq!(
        verify(&mut a, &json!(graph), json!([1, 0, 12]))[2],
        json!(b"deposit a 1\n")
    );
    graph.push(json!([2, 63, 1]));
    assert_eq!(a.request(&json!([58, graph])), Err((4, 65)));
}

#[test]
fn no_context_growth_for_repeated_random_access() {
    let mut a = Agent::open(None).unwrap();
    let call = a.tool(&json!({"q":"pattern"}))["data"][0]["example"].clone();
    let start = a.tool(&call);
    assert_eq!(start["data"][0], json!([1000000, 13000000]));
    let id = &start["ref"];
    for j in 0..36 {
        let n = j * 27391;
        let page=a.tool(&json!({"call":"pattern","ref":id,"args":[0,n],"remaining":400,"tokens":180,"reserve":220}));
        assert_eq!(
            page["data"][0],
            json!([58, [n, 13 * n, 13, 0, 2], 0, b"deposit a 17\n"])
        );
        assert!(page["left"].as_u64().unwrap() >= 220);
    }
    let ask = |id: &Value| json!({"call":"pattern","ref":id,"args":[1,0,13],"remaining":4096});
    let response = a.tool(&ask(id));
    assert_eq!(response["data"][0], json!([58, 0, b"deposit a 17\n"]));
    assert_eq!(a.tool(&ask(&response["ref"]))["fault"], "reference");
    for _ in 0..8 {
        a.tool(&json!({"call":"events","take":0,"remaining":1024}));
    }
    assert_eq!(a.tool(&ask(id))["fault"], "reference");
}
