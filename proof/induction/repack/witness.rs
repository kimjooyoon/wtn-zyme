use crate::batch::Batch;
use serde_json::Value;
use std::fmt::Write as _;

pub(super) fn witness(
    live: &mut String,
    names: &mut Vec<String>,
    id: usize,
    batch: &Batch,
    n: usize,
    reply: &Value,
    trace: bool,
) {
    let marks = |rows: &[[usize; 3]]| {
        rows.iter()
            .map(|[i, p, w]| format!("({i},{p},{w})"))
            .collect::<Vec<_>>()
            .join(",")
    };
    let actual: Vec<[usize; 3]> = serde_json::from_value(reply[2].clone()).unwrap();
    writeln!(
        live,
        "def observed{id} : Reply := ⟨{},[{}]⟩",
        reply[1],
        marks(&actual)
    )
    .unwrap();
    if !trace {
        return;
    }
    let front = batch.map.len() - 2 * n;
    let [node, end, _] = batch.map[front];
    let args = format!(
        "(⟨{:?},[{}]⟩ : Reply) {node} [{:?},{:?}] {}",
        &batch.data[..end],
        marks(&batch.map[..front]),
        b"pay alpha beta 21\n",
        b"withdraw alpha 3\n",
        n - 1
    );
    writeln!(
        live,
        "theorem trace{id} : repeatTail {args} = observed{id} := by decide +kernel"
    )
    .unwrap();
    writeln!(live, "theorem flat{id} : expanded {args} = observed{id} := (exactReply {args}).symm.trans trace{id}").unwrap();
    names.push(format!("``trace{id}"));
    names.push(format!("``flat{id}"));
}
