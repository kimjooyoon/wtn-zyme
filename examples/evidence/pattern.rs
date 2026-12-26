use super::{
    Channel,
    host::{Stage, add, check_bytes, decode, history, line, snapshot},
    judge::sha,
};
use serde_json::{Value, json};
use std::{
    io::{BufRead, Write},
    time::Instant,
};

fn exchange(c: &mut Channel, frame: &[u8], buf: &mut Vec<u8>) {
    buf.clear();
    c.input.write_all(frame).unwrap();
    assert!(c.output.read_until(b'\n', buf).unwrap() > 0);
}

fn timed(c: &mut Channel, packets: [Value; 2]) -> Value {
    let tx = packets.map(|q| line(&q));
    let expected = tx.each_ref().map(|p| {
        let mut v = vec![];
        exchange(c, p, &mut v);
        assert!(decode(&v)[0].as_u64().is_some());
        v
    });
    let mut out = Vec::with_capacity(expected.iter().map(Vec::len).max().unwrap());
    let mut samples = [vec![], vec![]];
    for round in 0..22 {
        for i in [round % 2, 1 - round % 2] {
            let t = Instant::now();
            exchange(c, &tx[i], &mut out);
            let ns = t.elapsed().as_nanos() as u64;
            assert_eq!(expected[i], out);
            if round >= 4 {
                samples[i].push(ns);
            }
        }
    }
    let med = samples.each_ref().map(|s| {
        let mut v = s.clone();
        v.sort_unstable();
        (v[8] + v[9]) / 2
    });
    json!([
        tx.each_ref().map(Vec::len),
        expected.each_ref().map(Vec::len),
        med,
        samples
    ])
}

pub(super) fn run(c: &mut Channel) -> Value {
    let mut runs = vec![];
    for n in [1usize, 32, 4094] {
        let mut nodes = vec![json!([1, 1]), json!([1, 0])];
        nodes.extend((0..n).map(|_| json!([5, 1, [0, 1]])));
        let flat = json!([2, nodes]);
        let inputs = json!([[97, 49], 17]);
        let graph = json!([
            [0, [2, [[1, 1], [1, 0], [5, 1, [0, 1]]]], inputs],
            [2, 0, n]
        ]);
        let shapes = [json!([45, flat]), json!([58, graph])];
        let old = c.call(&shapes[0]);
        let plan = c.call(&shapes[1]);
        let data = b"deposit a1 17\n".repeat(n);
        assert_eq!((old[0].as_u64(), plan[0].as_u64()), (Some(45), Some(58)));
        assert_eq!(plan[1], n);
        assert_eq!(plan[2], data.len());
        let first = json!([46, old[1], flat, inputs]);
        let new = json!([58, plan[3], graph, [1, 0, 1048576]]);
        let last = json!([58, plan[3], graph, [0, n - 1]]);
        let original = c.call(&first);
        let projected = c.call(&new);
        let selected = c.call(&last);
        assert_eq!(original[0], 46);
        assert_eq!(projected[0], 58);
        assert_eq!(original[1], projected[2]);
        let raw: Vec<u8> = serde_json::from_value(projected[2].clone()).unwrap();
        check_bytes(&raw, &data);
        assert_eq!(selected[1][1], original[2][n - 1][1]);
        assert_eq!(selected[1][2], original[2][n - 1][2]);
        assert_eq!(selected[3], json!(b"deposit a1 17\n"));
        let stage = Stage::new();
        let a = stage.dir("flat");
        let b = stage.dir("pattern");
        let flat_bytes: Vec<u8> = serde_json::from_value(original[1].clone()).unwrap();
        check_bytes(&add(&a, &flat_bytes), &add(&b, &raw));
        let file = history(&a);
        check_bytes(&file, &history(&b));
        let request = b"balance a1\naudit\n";
        let snapshot_a = snapshot(&a, request);
        check_bytes(&snapshot_a, &snapshot(&b, request));
        let records = super::host::lines(&snapshot_a);
        assert_eq!(records[0]["has"], n * 17);
        assert_eq!(records[1]["issued"], n * 17);
        assert_eq!(records[1]["adds_up"], true);
        runs.push(json!({"n":n,"pin":plan[3],"payload":[data.len(),sha(&data)],"ledger":[file.len(),sha(&file),sha(&snapshot_a),n*17],"compile":timed(c,shapes),"emit":timed(c,[first.clone(),new]),"last":timed(c,[first,last])}));
    }
    json!({"v":1,"trials":runs,"fields":["tx_B","rx_B","median_ns","samples_ns"],"order":["flat","pattern"],"clock":"jsonl_roundtrip","scope":["shape_vs_dag","bytes_offsets_vs_bytes","full_vs_last"],"gate":"files_snapshot_payload_offsets"})
}
