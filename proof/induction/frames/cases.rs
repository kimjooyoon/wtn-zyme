use super::{Value, fixtures, from_str, json};

#[derive(Clone, Copy, PartialEq)]
pub enum Proof {
    Adaptive,
    Direct,
    Necessary,
}

pub struct Sample {
    pub spec: Value,
    pub rows: Vec<Value>,
    pub kind: Proof,
}

fn fixture(slot: u8) -> Value {
    let text = match slot {
        0 => include_str!("../../../streams/0.json"),
        1 => include_str!("../../../streams/1.json"),
        5 => include_str!("../../../streams/5.json"),
        _ => unreachable!(),
    };
    from_str(text).unwrap()
}

pub fn adaptive() -> Vec<Sample> {
    let instances = fixtures::instances();
    let table: Vec<([u8; 3], Vec<Value>)> = from_str(include_str!("rows.json")).unwrap();
    table
        .into_iter()
        .map(|([width, mask, view], rows)| {
            let spec = match (width, mask, view) {
                (4, 12, 1) => fixture(0),
                (4, 255, 1) => fixture(5),
                (6, _, _) => instances
                    .iter()
                    .find(|(s, _)| {
                        s[1] == width && s[2] == json!([0]) && s[3] == mask && s[4] == view
                    })
                    .unwrap()
                    .0
                    .clone(),
                _ => unreachable!(),
            };
            assert_eq!(
                json!([spec[1], spec[3], spec[4]]),
                json!([width, mask, view])
            );
            Sample {
                spec,
                rows,
                kind: Proof::Adaptive,
            }
        })
        .collect()
}

fn stream(mask: u64, view: u8, slots: [u8; 4], guard: &[[u8; 3]], roots: [u8; 4]) -> Value {
    let mut cells = slots.map(|v| json!([10, v])).to_vec();
    cells.extend(guard.iter().map(|g| json!(g)));
    cells.push(json!([54, cells.len() - 1]));
    cells.extend(roots.map(|v| json!([48, v])));
    json!([1, 4, [], mask, view, [1, 0, [], cells]])
}

fn direct_case(spec: Value) -> Sample {
    let mask = spec[3].as_u64().unwrap();
    let max = u64::MAX;
    let mut rows = if mask == 255 {
        vec![
            json!([
                [2, 1, 0, 23],
                [3, 1, 0, 2],
                [5, 1, 9, 12],
                [6, 2, 9, 0],
                [1, 1, 9, 0],
                [6, 1, 9, 0],
                [7, 1, 2, 21],
                [4, 2, 0, 19],
                [0, 2, 0, 0],
                [5, 2, 9, 2]
            ]),
            json!([[0, 1, 0, 0], [8, 2, 0, 0]]),
        ]
    } else {
        let op = if mask == 8 { 3 } else { 2 };
        let second = if mask == 12 { 3 } else { op };
        let denied = match mask {
            4 => 3,
            8 => 2,
            12 => 4,
            _ => unreachable!(),
        };
        vec![
            json!([
                [op, 0, 0, 1],
                [second, 65535, 0, 1000000000],
                [op, 65536, 0, 1],
                [op, 0, 1, 1],
                [op, 0, 0, 0],
                [second, 0, 0, 1000000001],
                [op, 0, 0, max]
            ]),
            json!([[op, 1, 0, 1], [op, 2, 0, 2], [denied, 1, 0, 1]]),
        ]
    };
    rows.push(json!([[max, 0, 0, 1]]));
    Sample {
        spec,
        rows,
        kind: Proof::Direct,
    }
}

pub fn direct() -> Vec<Sample> {
    let mut samples: Vec<_> = [0, 1, 5]
        .into_iter()
        .map(|id| direct_case(fixture(id)))
        .collect();
    for op in [35, 40] {
        let order = [3, 1, 0, 2];
        let roots = [2, 1, 3, 0];
        for (index, (mask, view)) in [(12, 1), (4, 1), (8, 1), (255, op % 2)]
            .into_iter()
            .enumerate()
        {
            if op == 40 && index == 0 {
                continue;
            }
            let k = roots[index];
            samples.push(direct_case(stream(mask, view, order, &[[op, k, k]], roots)));
        }
    }
    let id = [0, 1, 2, 3];
    for (spec, rows) in [
        (
            stream(255, 0, id, &[[32, 0, 1], [40, 4, 4]], id),
            json!([[2, 1, 0, 2], [2, u64::MAX, 0, 1]]),
        ),
        (stream(255, 0, id, &[[40, 1, 0]], id), json!([[2, 1, 0, 2]])),
        (
            stream(255, 0, id, &[[35, 3, 3]], [0, 2, 1, 3]),
            json!([[2, 1, 0, 2]]),
        ),
        (
            stream(255, 0, [0, 1, 2, 4], &[[40, 0, 0]], id),
            json!([[0, 1, 0, 0], [2, 1, 0, 9]]),
        ),
    ] {
        samples.push(Sample {
            spec,
            rows: vec![rows],
            kind: Proof::Necessary,
        });
    }
    samples
}
