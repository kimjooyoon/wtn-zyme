mod fixtures;
#[path = "../feedback/stream.rs"]
mod stream;
mod verify;
mod witness;

use serde_json::{Value, from_str, from_value, json};
use std::io::{self, BufRead};
use wtn_zyme::{Agent, Fault, flow::Flow};

type Input = Result<Vec<u64>, Fault>;

fn execute(flow: &Flow, variant: u8, rows: &[Input], reject: Option<(usize, Fault)>) -> Value {
    execute_stream(
        flow,
        variant,
        rows.iter().map(|entry| entry.as_deref().map_err(|e| *e)),
        reject,
    )
}

fn execute_stream<'a>(
    flow: &Flow,
    variant: u8,
    rows: impl Iterator<Item = Result<&'a [u64], Fault>>,
    reject: Option<(usize, Fault)>,
) -> Value {
    let mut pulled = 0;
    let mut calls = vec![];
    let stream = rows.inspect(|_| pulled += 1);
    let result = flow.execute(variant, stream, |i, event, reply| {
        calls.push(json!([i, event.unwrap(), reply]));
        if let Some((at, fault)) = reject
            && at == i
        {
            return Err(fault);
        }
        Ok(())
    });
    let verdict = match result {
        Ok(r) => json!([1, r.state, r.last, r.consumed, r.emitted]),
        Err((code, at)) => json!([0, code, at]),
    };
    json!([pulled, calls, verdict])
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
                let prefix: Vec<u64> = from_value(request[2].clone()).unwrap();
                let repeat: usize = from_value(request[3].clone()).unwrap();
                let mut rows = vec![Ok(prefix); repeat];
                rows.extend(from_value::<Vec<Input>>(request[4].clone()).unwrap());
                let reject = from_value(request[5].clone()).unwrap();
                Value::Array(
                    flow.strategies()
                        .into_iter()
                        .map(|id| json!([id, execute(&flow, id, &rows, reject)]))
                        .collect(),
                )
            }
            _ => unreachable!(),
        };
        println!("{result}");
    }
}
