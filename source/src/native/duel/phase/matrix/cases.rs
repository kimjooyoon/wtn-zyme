use super::*;
use std::{fmt::Write, time::Instant};
use wtn_zyme::{
    Agent,
    book::phase::matrix::{Matrix, seal},
};

pub(super) struct Job {
    pub ledger: Vec<u8>,
    pub original: Vec<u8>,
    pub frame: Vec<u8>,
    pub tag: String,
    pub answer: Vec<u8>,
    pub id: Value,
    pub compile_ns: u64,
}

struct Shape {
    dims: [usize; 4],
    windows: Vec<[usize; 3]>,
    compact: Value,
    day: usize,
}

fn shape(i: usize) -> Result<Shape> {
    let (dims, windows, compact, day) = match i {
        0 => (
            [0, 2, 4096, 4],
            (0..64).map(|j| [j, 1800, 2]).collect(),
            json!([[0, 1800, 2, 1, 64]]),
            0,
        ),
        1 => (
            [0, 1, 32768, 1],
            (0..256).rev().map(|j| [j, 16000, 2]).collect(),
            json!([[255, 16000, 2, -1, 256]]),
            1,
        ),
        2 => (
            [65535, 65535, 1, 32768],
            vec![[0, 1, 1]],
            json!([[0, 1]]),
            0,
        ),
        3 => (
            [0, 1, 6, 2],
            vec![[2, 3, 1], [1, 3, 1], [2, 3, 1]],
            json!([[2, 3, 1, -1, 2], [2, 3]]),
            0,
        ),
        4 => (
            [3, 65, 500, 3],
            vec![[0, 1, 1], [2, 6, 73], [1, 25, 20], [0, 500, 1]],
            json!([[0, 1], [2, 6, 73], [1, 25, 20], [0, 500]]),
            1,
        ),
        5 => (
            [0, 1, 32768, 1],
            vec![[0, 32768, 1]; 256],
            json!([[0, 32768, 1, 0, 256]]),
            0,
        ),
        _ => return Err("matrix_case".into()),
    };
    Ok(Shape {
        dims,
        windows,
        compact,
        day,
    })
}

fn seed(i: usize, s: &Shape) -> Result<(String, Vec<&'static str>)> {
    let [first, step, n, _] = s.dims;
    let mut ledger = String::from("deposit a0 1000000\n");
    let mut labels = vec!["missing"; n];
    for k in 0..[256, 1024, 1, 3, 80, 8][i] {
        let pos = if i == 3 { [0, 3, 4][k] } else { k * 197 % n };
        let id = first + pos * step;
        writeln!(ledger, "offer c{id} a0 20")?;
        labels[pos] = if k % 7 == 0 {
            writeln!(ledger, "cancel c{id} a0")?;
            "cancelled"
        } else {
            "offered"
        };
    }
    if s.day == 1 {
        ledger.push_str("day\n")
    }
    Ok((ledger, labels))
}

fn reference(s: &Shape, labels: &[&str], pin: &str) -> Result<Vec<u8>> {
    let mut columns = vec![];
    let indices: Vec<_> = labels
        .iter()
        .map(|v| {
            columns.iter().position(|x| x == v).unwrap_or_else(|| {
                columns.push(*v);
                columns.len() - 1
            })
        })
        .collect();
    let mut rows = vec![];
    for &[offset, n, stride] in &s.windows {
        let mut counts = vec![0usize; columns.len()];
        for k in 0..n {
            counts[indices[offset + stride * k]] += s.dims[3];
        }
        rows.push(counts);
    }
    Ok(serde_json::to_vec(
        &json!({"columns":columns,"day":s.day,"rows":rows,"revision":pin}),
    )?)
}

pub(super) fn make(i: usize) -> Result<Job> {
    let shape = shape(i)?;
    let (ledger, labels) = seed(i, &shape)?;
    let [first, step, n, repeat] = shape.dims;
    let pin = hash(ledger.as_bytes());
    let mut args = json!({
        "revision":pin,"ids":{"prefix":"c","first":first.to_string(),"step":step,"count":n,"grow":true},
        "windows":shape.windows,"repeat":repeat
    });
    if i == 4 {
        args["counts_only"] = json!(true)
    }
    let original = wire::request(&args);
    let target = json!([64, 135, pin, args, 1048576, 4096]);
    let mut agent = Agent::open(None).map_err(|_| "matrix_agent")?;
    let start = Instant::now();
    let result = agent.request(&target).map_err(|_| "matrix_compile")?;
    let compile_ns = u64::try_from(start.elapsed().as_nanos())?;
    let small = json!([64, 135, pin, shape.dims, shape.compact, 1048576, 4096]);
    let other = agent.request(&small).map_err(|_| "matrix_compact")?;
    check(result == other && result[6] == false, "matrix_forms")?;
    let frame = hex::decode(result[5].as_str().ok_or("matrix_hex")?)?;
    let approved = seal(&frame);
    let tag = hex::encode(approved);
    let m = Matrix::open(&frame, &approved).map_err(|_| "matrix_open")?;
    let prices = m.prices();
    let logical = (n + shape.windows.iter().map(|v| v[1]).sum::<usize>()) * repeat;
    check(
        m.positions() == logical
            && m.limit() == 1048576
            && hex::encode(m.revision()) == pin
            && result[2]
                == json!([
                    shape.windows.len(),
                    [first, first + step * (n - 1)],
                    prices,
                    1048576
                ])
            && result[3] == frame.len()
            && result[4] == tag,
        "matrix_binding",
    )?;
    let answer = reference(&shape, &labels, &pin)?;
    let fallback = m
        .snapshot(shape.day as u64, |id| {
            let index = (usize::from(id) - first) / step;
            (labels[index] != "missing").then_some(labels[index])
        })
        .map_err(|_| "matrix_general")?;
    check(fallback == answer, "matrix_reference")?;
    let id = json!([
        shape.dims,
        shape.windows.len(),
        prices,
        [
            original.len(),
            serde_json::to_vec(&small)?.len(),
            frame.len(),
            answer.len()
        ],
        pin,
        hash(&original),
        tag,
        hash(&answer),
        hash(&frame),
        shape.day
    ]);
    Ok(Job {
        ledger: ledger.into_bytes(),
        original,
        frame,
        tag,
        answer,
        id,
        compile_ns,
    })
}
