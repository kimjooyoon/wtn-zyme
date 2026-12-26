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

fn compare_replay(a: &mut Agent, source: &Value, args: &Value, expected_op: u64) -> Value {
    let key = a.request(&json!([45, source])).unwrap()[1].take();
    let original = json!([46, key, source, args]);
    let truth = a.request(&original).unwrap();
    let chosen = a.request(&json!([61, source, args])).unwrap();
    assert_eq!(chosen[0], 61);
    let frame = &chosen[1];
    assert_eq!(frame[0], expected_op);
    assert_eq!(chosen[3], key);
    let encoded = serde_json::to_vec(&truth).unwrap();
    assert_eq!(chosen[4], hex::encode(Sha256::digest(&encoded)));
    let n = serde_json::to_vec(&original).unwrap().len();
    let k = serde_json::to_vec(frame).unwrap().len();
    assert_eq!(chosen[2], json!([n, k]));
    if expected_op == 46 {
        assert_eq!(*frame, original)
    } else {
        assert!(k < n)
    }
    let wire = a.respond(Ok(frame.clone()));
    assert_eq!(serde_json::to_vec(&wire).unwrap(), encoded);
    assert_eq!(
        rmp_serde::to_vec(&wire).unwrap(),
        rmp_serde::to_vec(&truth).unwrap()
    );
    chosen
}

#[test]
fn factor_only_with_source_reply_and_size_witnesses() {
    let mut a = Agent::certified().unwrap();
    for (v, n, op) in [(2, 1, 46), (2, 2, 46), (2, 4094, 58), (1, 150, 46)] {
        let mut nodes = vec![json!([1, 1]), json!([1, 0])];
        nodes.extend((0..n).map(|_| json!([5, 1, [0, 1]])));
        let args = json!([[97], 17]);
        let result = compare_replay(&mut a, &json!([v, nodes]), &args, op);
        if op == 58 {
            let graph = json!([[0, [2, [[1, 1], [1, 0], [5, 1, [0, 1]]]], args], [2, 0, n]]);
            assert_eq!(a.request(&json!([61, graph])).unwrap(), result);
            for path in [1, 3] {
                let mut altered = result[1].clone();
                if path == 1 {
                    altered[1] = json!("0".repeat(64))
                } else {
                    altered[3][1] = json!("0".repeat(64))
                }
                assert_eq!(a.request(&altered), Err((31, 0)));
            }
            let mut altered = result[1].clone();
            altered[2][0][2][1] = json!(19);
            assert_eq!(a.request(&altered), Err((31, 0)));
        }
    }
    let mut nodes = vec![
        json!([1, 1]),
        json!([1, 0]),
        json!([5, 0, [0, 1]]),
        json!([1, 0]),
    ];
    for _ in 0..72 {
        nodes.extend([json!([5, 1, [0, 3]]), json!([5, 3, [0, 1]])]);
    }
    let p = compare_replay(&mut a, &json!([2, nodes]), &json!([[97], 1, 9000]), 58);
    assert_eq!(p[1][2][1], json!([3, 0, 1, 2]));
    let mut alt = nodes;
    alt.last_mut().unwrap()[1] = json!(0);
    compare_replay(&mut a, &json!([2, alt]), &json!([[97], 1, 9000]), 46);
}

#[test]
fn nested_replay_closes_dependencies_and_rebases_original_nodes() {
    let mut a = Agent::open(None).unwrap();
    let graph = json!([
        [
            0,
            [
                2,
                [
                    [1, 1],
                    [1, 0],
                    [5, 1, [0, 1]],
                    [1, 1],
                    [1, 0],
                    [5, 1, [3, 4]],
                    [5, 3, [3, 4]]
                ]
            ],
            [[120], 1, [98], 99]
        ],
        [3, 0, 1, 2],
        [0, [2, [[1, 3], [5, 7, [0]]]], [[1, 2, 255]]],
        [1, 1, 2],
        [2, 3, 52],
        [3, 4, 1, 152]
    ]);
    let result = a.request(&json!([61, graph])).unwrap();
    assert_eq!(result[1][0], 58);
    let mut source = vec![
        json!([1, 1]),
        json!([1, 0]),
        json!([5, 3, [0, 1]]),
        json!([1, 3]),
        json!([5, 7, [3]]),
    ];
    for _ in 0..50 {
        source.extend([
            json!([5, 1, [0, 1]]),
            json!([5, 3, [0, 1]]),
            json!([5, 7, [3]]),
        ]);
    }
    let src = json!([2, source]);
    let key = a.request(&json!([45, src])).unwrap()[1].take();
    assert_eq!(result[3], key);
    let reference = a
        .request(&json!([46, key, src, [[98], 99, [1, 2, 255]]]))
        .unwrap();
    assert_eq!(a.request(&result[1]).unwrap(), reference);
    let wrong = json!([2, [[1, 0], [1, 1], [5, 1, [1, 0]]]]);
    let wrong_key = a.request(&json!([45, wrong])).unwrap()[1].take();
    let g = json!([deposit(7)]);
    let pin = a.request(&json!([58, g])).unwrap()[3].take();
    assert_eq!(
        a.request(&json!([58, pin, g, [3, wrong_key]])),
        Err((31, 0))
    );
    for graph in [
        json!([deposit(1), [2, 0, 4095]]),
        json!([deposit(1), [2, 0, 1u64 << 40]]),
        json!([
            [0, [2, [[1, 3], [5, 7, [0]]]], [vec![254; 4096]]],
            [2, 0, 256]
        ]),
    ] {
        assert!(matches!(a.request(&json!([61, graph])), Err((4, _))));
    }
}

#[test]
fn packet_handles_export_without_full_context_or_authority() {
    let mut a = Agent::open(None).unwrap();
    let spec = a.tool(&json!({"q":"repack","tokens":1024}));
    let mut q = spec["data"][0]["example"].clone();
    q["tokens"] = json!(160);
    let page = a.tool(&q);
    assert_eq!(page["data"][0][0], 58);
    let id = &page["ref"];
    let packet = a.request(&json!([61, id])).unwrap();
    let raw = serde_json::to_vec(&packet).unwrap();
    assert_eq!(page["data"][0][2], raw.len());
    for at in (0..raw.len()).step_by(21) {
        let piece =
            a.tool(&json!({"call":"repack","ref":id,"args":[at,21],"remaining":256,"tokens":160}));
        assert_eq!(
            piece["data"][0][1],
            hex::encode(&raw[at..(at + 21).min(raw.len())])
        );
    }
    assert_eq!(a.request(&json!([61, id])).unwrap(), packet);
    let report = a.request(&packet).unwrap();
    assert_eq!(report[2].as_array().unwrap().len(), 128);
    assert_eq!(a.request(&json!([61, 4096])), Err((36, 0)));
}

#[test]
fn candidate_admission_counts_the_complete_shape_request() {
    let mut a = Agent::open(None).unwrap();
    let mut body = vec![];
    for i in 0..4 {
        body.extend([json!([1, 3]), json!([5, 7, [2 * i]])]);
    }
    body.extend((0..12).map(|_| json!([5, 17, []])));
    for (length, op) in [(1048571, 58), (1048572, 46), (1048576, 46)] {
        let trim = 1048569 + 113 - length;
        let mut args = vec![vec![100u8; 65535]; 4];
        args[3].truncate(65535 - trim / 4);
        args[3][..trim % 4].fill(99);
        let graph = json!([
            [0, [2, &body[..9]], args],
            [3, 0, 4, 1],
            [2, 1, 11],
            [1, 0, 2]
        ]);
        assert_eq!(serde_json::to_vec(&graph).unwrap().len(), length);
        let header = a.request(&json!([58, graph]));
        if op == 46 {
            assert_eq!(header, Err((4, 0)));
        } else {
            assert_eq!(header.unwrap()[1], 16);
        }
        let out = a
            .request(&json!([61, [2, body], args]))
            .map(|v| (v[1][0].as_u64(), v[2].clone()));
        let (selected, sizes) = out.unwrap();
        assert_eq!(selected, Some(op));
        let base = length + 149;
        assert_eq!(
            sizes,
            json!([base, if op == 46 { base } else { length + 143 }])
        );
    }
}
