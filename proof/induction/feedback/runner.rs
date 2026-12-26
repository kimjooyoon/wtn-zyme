mod fixtures;
mod stream;
mod verify;
mod witness;

use serde_json::{Value, from_str, from_value, json};
use std::io::{self, BufRead};
use wtn_zyme::{Agent, Fault, flow::Flow};

type Input = Result<Vec<u64>, Fault>;

fn item((tag, data): (u8, Value)) -> Input {
    match tag {
        0 => Ok(from_value(data).unwrap()),
        1 => Err(from_value(data).unwrap()),
        _ => unreachable!(),
    }
}

fn execute(flow: &Flow, variant: u8, rows: &[Input], ceiling: usize) -> Value {
    let mut pulled = 0;
    let mut calls = vec![];
    let mut effect = 0;
    let stream = rows.iter().map(|entry| {
        pulled += 1;
        entry.as_deref().map_err(|e| *e)
    });
    let result = flow.execute(variant, stream, |i, event, reply| {
        let event = event.unwrap();
        calls.push(json!([i, event, reply]));
        let before = effect;
        effect += i + 1 + (event[0] + reply[0] + reply[2] % 17) as usize;
        if effect > ceiling {
            return Err((92, before));
        }
        Ok(())
    });
    let verdict = match result {
        Ok(r) => json!([1, r.state, r.last, r.consumed, r.emitted]),
        Err((code, at)) => json!([0, code, at]),
    };
    json!([effect, [pulled, calls, verdict]])
}

fn main() {
    let mut agent = Agent::open(None).unwrap();
    if let Some(index) = std::env::args().nth(1) {
        let select = (!index.is_empty()).then(|| index.parse().unwrap());
        println!("{}", verify::check(&mut agent, select));
        return;
    }
    for line in io::stdin().lock().lines() {
        let request: Value = from_str(&line.unwrap()).unwrap();
        let result = match request[0].as_u64().unwrap() {
            0 => agent.request(&request[1]).unwrap(),
            1 => {
                let flow = Flow::compile(&request[1]).unwrap();
                let rows: Vec<Input> = from_value::<Vec<_>>(request[2].clone())
                    .unwrap()
                    .into_iter()
                    .map(item)
                    .collect();
                let ceiling = from_value(request[3].clone()).unwrap();
                Value::Array(
                    flow.strategies()
                        .into_iter()
                        .map(|id| json!([id, execute(&flow, id, &rows, ceiling)]))
                        .collect(),
                )
            }
            _ => unreachable!(),
        };
        println!("{result}");
    }
}
