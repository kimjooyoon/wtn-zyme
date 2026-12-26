use std::{hint::black_box, time::Instant};
use wtn_zyme::compile;
fn main() {
    let workload: &[(&[u8], usize)] = &[
        (&[10, 0, 138, 37, 148, 36, 48], 1),
        (&[10, 0, 10, 1, 44, 4, 10, 0, 35, 54, 48], 2),
        (&[10, 0, 10, 1, 32, 4, 34, 131, 38, 48], 2),
    ];
    for (i, &(src, m)) in workload.iter().enumerate() {
        let p = compile(src).unwrap();
        let mut k = p.kernel().unwrap();
        let n = 4096;
        let data = (0..n * m)
            .map(|i| ((i * 31) % 101) as u64)
            .collect::<Vec<_>>();
        let mut a = vec![0; n * k.width()];
        let mut b = a.clone();
        let repeat = 128;
        let mut samples = vec![];
        for pass in 0..7 {
            let mut times = [0; 2];
            for j in 0..2 {
                let mode = (j + pass) % 2;
                let start = Instant::now();
                if mode == 0 {
                    for _ in 0..repeat {
                        for (row, y) in black_box(&data)
                            .chunks_exact(m)
                            .zip(a.chunks_exact_mut(k.width()))
                        {
                            y.copy_from_slice(k.apply(row).unwrap());
                        }
                        black_box(&a);
                    }
                } else {
                    for _ in 0..repeat {
                        k.batch(black_box(&data), &mut b).unwrap();
                        black_box(&b);
                    }
                }
                times[mode] = start.elapsed().as_nanos();
            }
            assert_eq!(a, b);
            samples.push(times);
        }
        println!("[{i},{},{},{samples:?}]", n * repeat, a.iter().sum::<u64>());
    }
}
