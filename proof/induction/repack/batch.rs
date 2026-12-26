use crate::wire::{Wire, sha};
use serde_json::{Value, json, to_vec};

pub(super) type Event = [u64; 4];
pub(super) type View = [u64; 7];

pub(super) struct Batch {
    src: Value,
    args: Value,
    pub(super) rows: Vec<Event>,
    pub(super) data: Vec<u8>,
    pub(super) map: Vec<[usize; 3]>,
}

impl Batch {
    pub(super) fn new(grant: u64, deposit: u64, n: usize) -> Self {
        let mut nodes = vec![json!([1, 1])];
        let mut inputs = vec![json!(b"alpha")];
        let mut rows = vec![];
        let mut data = vec![];
        let mut map = vec![];
        let mut emit = |id: usize, event: Event, statement: &str| {
            rows.push(event);
            map.push([id, data.len(), statement.len()]);
            data.extend_from_slice(statement.as_bytes());
        };
        for (op, amount) in [(0, grant), (1, deposit)] {
            if amount == 0 {
                continue;
            }
            let id = nodes.len();
            nodes.push(json!([1, 0]));
            inputs.push(json!(amount));
            nodes.push(json!([5, op, [0, id]]));
            let label = if op == 0 { "grant" } else { "deposit" };
            emit(
                id + 1,
                [3 - op, 0, 0, amount],
                &format!("{label} alpha {amount}\n"),
            );
        }
        let b = nodes.len();
        nodes.extend([json!([1, 1]), json!([1, 0]), json!([1, 0])]);
        inputs.extend([json!(b"beta"), json!(21), json!(3)]);
        for _ in 0..n {
            emit(nodes.len(), [7, 0, 1, 21], "pay alpha beta 21\n");
            nodes.push(json!([5, 2, [0, b, b + 1]]));
            emit(nodes.len(), [4, 0, 0, 3], "withdraw alpha 3\n");
            nodes.push(json!([5, 3, [0, b + 2]]));
        }
        Self {
            src: json!([2, nodes]),
            args: Value::Array(inputs),
            rows,
            data,
            map,
        }
    }

    pub(super) fn compile(&self, z: &mut Wire) -> (Value, Value, Value) {
        let ticket = z.ask(json!([45, self.src]));
        assert_eq!(ticket[0], 45);
        let direct = json!([46, ticket[1], self.src, self.args]);
        let expected = json!([46, self.data, self.map]);
        assert_eq!(z.ask(direct.clone()), expected);
        let choice = z.ask(json!([61, self.src, self.args]));
        assert_eq!(choice[0], 61);
        let selected = &choice[1];
        let before = to_vec(&direct).unwrap().len();
        let after = to_vec(selected).unwrap().len();
        assert_eq!(choice[2], json!([before, after]));
        assert_eq!(choice[3], ticket[1]);
        assert_eq!(choice[4], sha(&to_vec(&expected).unwrap()));
        if selected[0] == 58 {
            assert!(after < before);
            assert_eq!(selected[3], json!([3, ticket[1]]));
            let front = self
                .rows
                .iter()
                .take_while(|e| matches!(e[0], 2 | 3))
                .count();
            assert_eq!(selected[2][1], json!([3, 0, front, 2]));
            assert_eq!(
                selected[2][2],
                json!([2, 1, (self.rows.len() - front) / 2 - 1])
            );
            assert_eq!(selected[2][3], json!([1, 0, 2]));
        } else {
            assert_eq!(*selected, direct);
        }
        assert_eq!(z.ask(selected.clone()), expected);
        (direct, selected.clone(), expected)
    }
}

pub(super) fn preview(
    z: &mut Wire,
    history: &[Event],
    rows: &[Event],
    prior: View,
) -> (usize, View) {
    let mut events = history.to_vec();
    events.extend(rows);
    let end = events.len();
    events.extend([[0, 0, 0, 0], [0, 1, 0, 0]]);
    let raw = z.ask(json!([38, events]));
    assert_eq!(raw[0], 38);
    let results = raw[1].as_array().unwrap();
    assert_eq!(results.len(), end + 2);
    assert!(results[..history.len()].iter().all(|row| row[0] == 1));
    if let Some(first) = results[history.len()..end]
        .iter()
        .position(|row| row[0] == 0)
    {
        return (first + 1, prior);
    }
    let a = &results[end];
    let b = &results[end + 1];
    (
        0,
        [&a[1], &a[2], &b[1], &b[2], &a[8], &a[9], &a[10]].map(|n| n.as_u64().unwrap()),
    )
}
