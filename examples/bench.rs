use std::{hint::black_box, time::Instant};
use wtn_zyme::compile;
fn main() {
    let src = include_bytes!("../fixtures/gate.z");
    let plan = compile(src).unwrap();
    let v = [serde_json::json!({"who":"ann","has":100})];
    let n = 100000;
    let start = Instant::now();
    for _ in 0..n {
        black_box(compile(black_box(src)).unwrap());
    }
    let c = start.elapsed().as_nanos() / n;
    let start = Instant::now();
    for _ in 0..n {
        black_box(plan.eval(black_box(&v)).unwrap());
    }
    println!("[{n},{c},{}]", start.elapsed().as_nanos() / n);
}
