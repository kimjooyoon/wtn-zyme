use std::{hint::black_box, time::Instant};
use wtn_zyme::compile;
fn main() {
    let p = compile(&[10, 0, 138, 37, 148, 36, 48]).unwrap();
    let mut k = p.kernel().unwrap();
    let n = 1_000_000u64;
    let mut sum = 0;
    let t = Instant::now();
    for i in 0..n {
        sum += black_box(k.apply(black_box(&[i % 32])).unwrap()[0]);
    }
    let dt = t.elapsed().as_nanos();
    assert_eq!(
        sum,
        (0..32u64).map(|i| i.clamp(10, 20)).sum::<u64>() * (n / 32)
    );
    println!("[{n},{dt},{sum}]")
}
