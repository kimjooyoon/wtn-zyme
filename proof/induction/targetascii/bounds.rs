use super::{
    Inputs, expected,
    wire::{Pair, Wire},
};
use serde_json::{Value, from_value, json};
use std::fmt::Write;

fn verify(reply: Value, pair: &[u8], rows: usize, raw: usize) -> (Option<usize>, usize) {
    let width = pair.len() / 2;
    if reply[0] == -1 {
        let at = if raw > 65535 {
            65535
        } else {
            3 + 1048576 / width
        };
        assert_eq!(reply, json!([-1, 4, at]));
        return (Some(reply[2].as_u64().unwrap() as usize), 0);
    }
    assert_eq!(reply[0], 46);
    let mut frame = reply;
    let data: Vec<u8> = from_value(frame[1].take()).unwrap();
    let offsets: Vec<[usize; 3]> = from_value(frame[2].take()).unwrap();
    assert!(raw <= 65535 && data.len() <= 1048576);
    assert_eq!(offsets.len(), rows);
    assert_eq!(data.len(), rows * width);
    for (i, ([node, at, size], actual)) in offsets
        .into_iter()
        .zip(data.chunks_exact(width))
        .enumerate()
    {
        assert_eq!([node, at, size], [3 + i, i * width, width]);
        let begin = (i % 2) * width;
        assert_eq!(actual, &pair[begin..begin + width]);
    }
    (None, data.len())
}

pub fn probe(pair: &mut Pair, tests: &Value) -> (Value, String) {
    let mut lean = String::from("def limits : List Boundary := [\n");
    let mut seen = vec![];
    let cases: Vec<[usize; 4]> = from_value(tests.clone()).unwrap();
    for (i, &[name, who, raw, rows]) in cases.iter().enumerate() {
        let mut body = vec![json!([1, 2]), json!([1, 1]), json!([1, 3])];
        body.extend((0..rows).map(|i| json!([5, if i % 2 == 0 { 8 } else { 6 }, [0, 1, 2]])));
        let src = json!([1, body]);
        let next = json!([2, body]);
        let v1 = pair.compile(&src);
        let v2 = pair.compile(&next);
        assert_eq!(v1[0], 45);
        assert_eq!(v2[0], 45);
        assert_eq!(v1[2], v2[2]);
        let input: Inputs = [
            vec![65; name],
            vec![45; who],
            (0..raw).map(|i| i as u8).collect(),
        ];
        let lines: Vec<u8> = from_value(expected(&input, true)[1].take()).unwrap();
        let values = json!(input);
        let emit = |wire: &mut Wire, ticket: &Value, program: &Value| {
            verify(wire.run(ticket, program, &values), &lines, rows, raw)
        };
        let observed = emit(&mut pair.old, &v1, &src);
        assert_eq!(observed, emit(&mut pair.now, &v1, &src));
        assert_eq!(observed, emit(&mut pair.now, &v2, &next));
        let (fault, size) = observed;
        let err = fault.map_or("none".to_string(), |n| format!("some {n}"));
        let end = if i + 1 == cases.len() { "" } else { "," };
        writeln!(lean, " ⟨{name},{who},{raw},{rows},{err},{size}⟩{end}").unwrap();
        seen.push(observed);
    }
    lean.push_str("]\ntheorem boundaries : limits.all limitOK = true := by decide +kernel\n");
    (json!(seen), lean)
}
