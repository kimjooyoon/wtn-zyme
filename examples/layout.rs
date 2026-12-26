#[path = "../perf/src/meter.rs"]
mod meter;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{hint::black_box, time::Instant};
use wtn_zyme::compile;

fn measure(ops: usize, op: u8, rows: usize) -> Value {
    let mut src = vec![10, 0];
    for _ in 0..ops {
        src.extend([129, op])
    }
    src.push(48);
    let xs: Vec<u64> = (0..rows as u64).map(|i| i + 1).collect();
    let mut ys = vec![0; rows];
    let start = meter::reset();
    let timer = Instant::now();
    let plan = compile(black_box(&src)).unwrap();
    let compile_ns = timer.elapsed().as_nanos() as u64;
    let compile_peak = meter::peak(start);
    let base = meter::reset();
    let timer = Instant::now();
    let mut k = plan.kernel().unwrap();
    let build_ns = timer.elapsed().as_nanos() as u64;
    k.batch(&xs, &mut ys).unwrap();
    let kernel_peak = meter::peak(base);
    let warm = meter::reset() - base;
    let timer = Instant::now();
    k.batch(black_box(&xs), black_box(&mut ys)).unwrap();
    let batch_ns = timer.elapsed().as_nanos() as u64;
    let run_peak = meter::peak(base + warm);
    let mut h = Sha256::new();
    for (&x, &y) in xs.iter().zip(&ys) {
        let a = ops as u64;
        let expect = if op == 32 {
            x + a
        } else if x > a {
            x - a
        } else {
            (a - x) % 2
        };
        assert_eq!(y, expect);
        h.update(y.to_le_bytes());
    }
    json!([
        op,
        ops,
        rows,
        compile_ns,
        build_ns,
        batch_ns,
        compile_peak,
        base - start,
        kernel_peak,
        warm,
        run_peak,
        (xs.len() + ys.len()) * 8,
        hex::encode(h.finalize())
    ])
}

fn main() {
    let cases = [(8192, 32), (8192, 44), (8, 32)];
    let report: Vec<_> = cases
        .into_iter()
        .map(|(ops, op)| measure(ops, op, 16384))
        .collect();
    println!("{}", json!([1, report]));
}
