use super::*;

pub const ARMS: [&str; 6] = [
    "wtn",
    "lowered",
    "folded",
    "consecutive",
    "compiled",
    "rebuild",
];
pub const REUSE: usize = 4;
pub const REBUILD: usize = 5;
pub const PAIRS: usize = 31;
pub const BLOCKS: usize = 2;
pub const COUNT: usize = ARMS.len();

#[derive(Clone, Default)]
pub struct Series {
    pub times: [[u64; PAIRS]; BLOCKS],
    pub first: u64,
    pub peak: usize,
}

#[derive(Clone, Copy)]
struct Summary {
    q: [[u64; 3]; BLOCKS],
    first: u64,
    peak: usize,
    independent: bool,
}

fn quantiles(mut row: [u64; PAIRS]) -> [u64; 3] {
    row.sort_unstable();
    [
        row[PAIRS / 2],
        row[(95 * PAIRS).div_ceil(100) - 1],
        row[PAIRS - 1],
    ]
}

fn near(a: u64, b: u64) -> bool {
    u128::from(a.max(b)) * 100 <= u128::from(a.min(b)) * 103
}

impl Summary {
    fn stable(self) -> bool {
        self.independent
            && self.q.iter().all(|q| near(q[0], q[1]))
            && (0..2).all(|i| near(self.q[0][i], self.q[1][i]))
    }
    fn rank(self) -> (u64, u64, u64) {
        let [p50, p95, max] = [0, 1, 2].map(|i| self.q[0][i].max(self.q[1][i]));
        (p95, p50, max)
    }
    fn hold(self, base: Self) -> Option<&'static str> {
        if !self.independent || !base.independent {
            return Some("duplicate");
        }
        if !self.stable() || !base.stable() {
            return Some("spread");
        }
        if self.first > base.first {
            return Some("first");
        }
        if self.peak > base.peak {
            return Some("heap");
        }
        if (0..2).any(|k| {
            self.q[0][k].max(self.q[1][k]) as u128 * 100
                >= base.q[0][k].min(base.q[1][k]) as u128 * 97
        }) {
            return Some("gain");
        }
        if self.q.iter().zip(base.q).any(|(q, r)| q[2] > r[2]) {
            return Some("tail");
        }
        None
    }
}

pub fn sample_series<const M: usize>(
    mut sample: impl FnMut(usize) -> Result<(u64, usize)>,
) -> Result<[Series; M]> {
    let mut series: [Series; M] = std::array::from_fn(|_| Series::default());
    for (arm, s) in series.iter_mut().enumerate() {
        (s.first, s.peak) = sample(arm)?;
    }
    for block in 0..BLOCKS {
        for n in 0..PAIRS {
            for offset in 0..M {
                let arm = (if block == 0 {
                    n + offset
                } else {
                    n + M - 1 - offset
                }) % M;
                let (ns, peak) = sample(arm)?;
                series[arm].times[block][n] = ns;
                series[arm].peak = series[arm].peak.max(peak);
            }
        }
    }
    Ok(series)
}

pub fn select(series: &[Series; COUNT], batch: bool) -> Result<(usize, Value)> {
    rank(series, ARMS, |i, stats| match i {
        0 => None,
        1 => stats[1].hold(stats[0]),
        REUSE if !batch => Some("batch_only"),
        _ => stats[i].hold(stats[1]).or_else(|| stats[i].hold(stats[0])),
    })
}

pub fn against_reference<const M: usize>(
    series: &[Series; M],
    names: [&str; M],
) -> Result<(usize, Value)> {
    rank(series, names, |i, stats| {
        if i == 0 {
            None
        } else {
            stats[i].hold(stats[0])
        }
    })
}

fn rank<const M: usize>(
    series: &[Series; M],
    names: [&str; M],
    hold: impl Fn(usize, &[Summary; M]) -> Option<&'static str>,
) -> Result<(usize, Value)> {
    if series
        .iter()
        .any(|s| s.first == 0 || s.times.iter().any(|r| r.contains(&0)))
    {
        return Err("clock".into());
    }
    let stats = series.each_ref().map(|s| Summary {
        q: s.times.map(quantiles),
        first: s.first,
        peak: s.peak,
        independent: s.times[0] != s.times[1],
    });
    let wtn = stats[0];
    let mut selected = 0;
    let mut rows = vec![];
    for (i, row) in stats.iter().enumerate() {
        let hold = hold(i, &stats);
        if i > 0 && hold.is_none() && row.rank() < stats[selected].rank() {
            selected = i;
        }
        let speed = if i == 0 {
            None
        } else {
            Some((0..BLOCKS).all(|k| row.q[k][1] <= wtn.q[k][1] / 1000))
        };
        rows.push(
            json!({"arm":names[i],"first_ns":row.first,"p50_p95_max_ns":row.q,
            "stable":row.stable(),"hold":hold,"peak_increment_B":row.peak,
            "p95_1000x":speed,"samples_ns":series[i].times}),
        );
    }
    Ok((selected, Value::Array(rows)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> [Series; COUNT] {
        [5100, 7000, 3000, 2000, 8000, 9000].map(|n| {
            let mut s = Series {
                times: [[n; PAIRS]; 2],
                first: n,
                peak: 0,
            };
            s.times[1][0] += 1;
            s
        })
    }

    #[test]
    fn every_alternative_is_compared_to_the_same_reference() {
        let names = ["base", "slow", "fast"];
        let [a, b, c, ..] = input();
        let mut series = [a, b, c];
        let (picked, rows) = against_reference(&series, names).unwrap();
        assert_eq!(picked, 2);
        assert_eq!(rows[1]["hold"], "first");
        series[2].peak = 1;
        let (picked, rows) = against_reference(&series, names).unwrap();
        assert_eq!(picked, 0);
        assert_eq!(rows[2]["hold"], "heap");
    }

    #[test]
    fn choose_only_for_independent_consistent_improvements() {
        assert_eq!(select(&input(), true).unwrap().0, 3);
        for (i, key) in ["duplicate", "spread", "first", "heap", "gain", "tail"]
            .iter()
            .enumerate()
        {
            let mut a = input();
            match i {
                0 => a[3].times[1] = a[3].times[0],
                1 => a[3].times[1] = [2500; PAIRS],
                2 => a[3].first = 5101,
                3 => a[3].peak = 1,
                4 => a[3].times = [[5000; PAIRS], [5001; PAIRS]],
                _ => a[3].times[1][2] = 8000,
            }
            let (picked, rows) = select(&a, true).unwrap();
            assert_eq!(picked, 2);
            assert_eq!(rows[3]["hold"], *key);
        }
        let mut a = input();
        a[0].times[0] = a[0].times[1];
        assert_eq!(select(&a, true).unwrap().0, 0);
        a[1].times[1][0] = 0;
        assert!(select(&a, true).is_err())
    }

    #[test]
    fn fallback_executes_wtn_and_one_off_cannot_amortize() {
        let mut a = input();
        a.swap(0, 3);
        for batch in [true, false] {
            let (choice, rows) = select(&a, batch).unwrap();
            assert_eq!(choice, 0);
            assert!(
                rows.as_array().unwrap()[1..]
                    .iter()
                    .all(|r| r["hold"].is_string())
            );
        }
        a.swap(0, REUSE);
        assert_eq!(select(&a, true).unwrap().0, REUSE);
        let (choice, rows) = select(&a, false).unwrap();
        assert_eq!(choice, 2);
        assert_eq!(rows[REUSE]["hold"], "batch_only");
        a.swap(REUSE, REBUILD);
        assert_eq!(select(&a, false).unwrap().0, REBUILD);
        a.swap(REBUILD, 1);
        assert_eq!(select(&a, true).unwrap().0, 1);
    }

    #[test]
    fn thousandfold_needs_both_paired_tails() {
        let mut a = input();
        a[0].times = [[2_000_000; PAIRS]; 2];
        a[0].times[0][0] += 1;
        assert_eq!(select(&a, true).unwrap().1[3]["p95_1000x"], true);
        a[0].times[1] = [1_999_999; PAIRS];
        assert_eq!(select(&a, true).unwrap().1[3]["p95_1000x"], false);
    }
}
