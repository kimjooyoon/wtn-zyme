use super::super::schedule::{MEDIUM, SHORT};
use super::*;
use std::{hint::black_box, time::Instant};
type Row = [u16; 12];
type Run = fn(&Matrix<'_>) -> u64;

#[inline(never)]
fn count(m: &Matrix<'_>, rows: &mut [Row], edges: &mut [[u16; 4]]) -> u64 {
    m.fill(rows, edges, false, |w, t| {
        for i in (w.start..=w.last()).step_by(w.step) {
            t[(17 * i + 5) % 12] += 1;
        }
    });
    black_box(rows)
        .iter()
        .map(|r| u64::from(r[1]) + u64::from(r[9]))
        .sum()
}

#[inline(never)]
fn fixed<const N: usize, const E: usize>(m: &Matrix<'_>) -> u64 {
    count(m, &mut [[0; 12]; N][..m.rows.len()], &mut [[0; 4]; E])
}

#[inline(never)]
fn allocated(m: &Matrix<'_>) -> u64 {
    let n = m.rows.len();
    count(m, &mut vec![[0; 12]; n], &mut vec![[0; 4]; n * 2])
}

#[test]
fn matrix_workspace() {
    let profile = std::env::var("ZYME_MATRIX_PAIRS").as_deref() == Ok("1");
    let short: Run = fixed::<SHORT, { 2 * SHORT }>;
    let medium: Run = fixed::<MEDIUM, { 2 * MEDIUM }>;
    let long: Run = fixed::<MAX, { 2 * MAX }>;
    for n in [1, 8, 16, 17, 32, 64, 65, 128, 256] {
        let data = (0..n)
            .map(|i| [i as u8, 0, 128, 0, 2, 0])
            .collect::<Vec<_>>();
        let m = Matrix {
            rows: &data,
            revision: [0; 32],
            limit: 10000,
            base: Seq {
                start: 0,
                step: 1,
                n: 1024,
            },
            repeat: 1,
            logical: 1024 + 128 * n,
        };
        let arms: [Run; 3] = [
            allocated,
            if n <= SHORT { short } else { long },
            if n <= SHORT {
                short
            } else if n <= MEDIUM {
                medium
            } else {
                long
            },
        ];
        let expected = (0..n)
            .flat_map(|k| (0..128).map(move |i| k + 2 * i))
            .filter(|i| matches!((17 * i + 5) % 12, 1 | 9))
            .count() as u64;
        for run in arms {
            assert_eq!(run(&m), expected)
        }
        if !profile {
            continue;
        }
        let mut samples = [[0u64; 3]; 31];
        let loops = 20000usize / n;
        for j in 0..35 {
            for turn in 0..3 {
                let arm = (turn + j) % 3;
                let f = arms[arm];
                let start = Instant::now();
                let mut sum = 0;
                for _ in 0..loops {
                    sum += f(black_box(&m))
                }
                let elapsed = start.elapsed().as_nanos();
                assert_eq!(sum, expected * loops as u64);
                if j >= 4 {
                    samples[j - 4][arm] = (elapsed / loops as u128) as u64
                }
            }
        }
        println!(
            "{}",
            json!([
                "phase_matrix_costs",
                "fill_ns",
                "heap",
                "fixed_16_256",
                "fixed_16_64_256",
                n,
                loops,
                samples
            ])
        );
    }
}
