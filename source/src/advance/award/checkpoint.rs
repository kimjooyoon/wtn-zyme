use super::series::{PAIRS, ROWS, digest, quantiles};
use serde_json::{Value, json};
use wtn_zyme::{checkpoint, compile};

#[rustfmt::skip]
#[path = "../../../../tests/original/checkpoint.rs"]
mod original;

pub const NAMES: [&str; 2] = ["pq_advance", "pq_window"];
pub const ARMS: [&str; 2] = ["wtn", "lowered"];
pub type Times = [[u64; PAIRS]; 2];
pub type Peaks = [u64; 2];
pub const FEATURES: [&str; 2] = ["wtn-zyme#checkpoint.advance", "wtn-zyme#checkpoint.observe"];

pub trait Rule {
    fn native(&self) -> u64;
    fn compiled(&self) -> Option<u64>;
}

impl Rule for [u64; 4] {
    fn native(&self) -> u64 {
        u64::from(original::successor(*self))
    }
    fn compiled(&self) -> Option<u64> {
        checkpoint::advance(self).ok()
    }
}

impl Rule for [u64; 5] {
    fn native(&self) -> u64 {
        match original::window(*self) {
            Ok(()) => 1,
            Err("pq_clock") => 2,
            Err("pq_window") => 0,
            _ => unreachable!(),
        }
    }
    fn compiled(&self) -> Option<u64> {
        checkpoint::observe(self).ok()
    }
}

fn random(i: u64) -> u64 {
    i.wrapping_mul(0x9e3779b97f4a7c15).rotate_left(27)
}

pub struct Trial<const N: usize> {
    pub name: &'static str,
    pub input: Vec<[u64; N]>,
    pub expected: Vec<u64>,
}

pub fn counters() -> Trial<4> {
    Trial::new(NAMES[0], |i| {
        let n = random(i);
        let h = 1 + (n >> 16);
        let r = n >> 7;
        match n % 12 {
            0 => [0, r, 1, r + 1],
            1 => [u64::MAX, r, 0, r + 1],
            2 => [h, u64::MAX, h + 1, 0],
            3 => [h, r, h, r + 1],
            4 => [h, r, h + 1, r],
            5 => [h, r, h + 2, r + 1],
            _ => [h, r, h + 1, r + 1],
        }
    })
}

pub fn timing() -> Trial<5> {
    Trial::new(NAMES[1], |i| {
        let n = random(i);
        let a = n >> 12;
        let end = a + 300;
        match n % 16 {
            0 => [u64::MAX - 299, u64::MAX - 2, u64::MAX, u64::MAX - 1, 6],
            1 => [a, a, end, a + 2, 300],
            2 => [a, a, end, end, 1],
            3 => [a, a + 1, end, a, 0],
            4 => [a, a, end + 1, a + 2, 2],
            5 => [a + 1, a, end, a + 2, 2],
            6 => [a, a, a, a, 0],
            _ => [a, a + 1, end, a + 1 + n % 299, n % 300],
        }
    })
}

impl<const N: usize> Trial<N>
where
    [u64; N]: Rule,
{
    fn new(name: &'static str, make: fn(u64) -> [u64; N]) -> Self {
        let input: Vec<_> = (0..ROWS as u64).map(make).collect();
        let expected = input.iter().map(Rule::native).collect();
        Self {
            name,
            input,
            expected,
        }
    }
    pub fn execute(&self, arm: usize, output: &mut [u64]) -> Option<()> {
        if output.len() != self.input.len() {
            return None;
        }
        match arm {
            0 => {
                for (row, out) in self.input.iter().zip(output) {
                    *out = row.native();
                }
            }
            1 => {
                for (row, out) in self.input.iter().zip(output) {
                    *out = row.compiled()?;
                }
            }
            _ => return None,
        }
        Some(())
    }
    pub fn record(&self, first: [u64; 2], peak: Peaks, samples: Times) -> Option<Value> {
        let spec = checkpoint::ir();
        let bytes: Vec<u8> = serde_json::from_value(spec[self.name][0].clone()).ok()?;
        let plan = compile(&bytes).ok()?;
        let mut kernel = plan.kernel().ok()?;
        let mut got = vec![u64::MAX; ROWS];
        for arm in [0, 1] {
            got.fill(u64::MAX);
            self.execute(arm, &mut got)?;
            if got != self.expected {
                return None;
            }
        }
        got.fill(u64::MAX);
        kernel.batch(self.input.as_flattened(), &mut got).ok()?;
        if got != self.expected
            || peak != [0, 0]
            || first.contains(&0)
            || samples.iter().any(|s| s.contains(&0))
        {
            return None;
        }
        let stats = samples.map(quantiles);
        let mut counts = [0usize; 3];
        for &y in &got {
            *counts.get_mut(usize::try_from(y).ok()?)? += 1;
        }
        if counts[..if N == 4 { 2 } else { 3 }].contains(&0) {
            return None;
        }
        Some(json!({"case":self.name,"counts":counts,"width":N,
            "input_sha256":digest(&serde_json::to_vec(self.input.as_flattened()).ok()?),
            "output_sha256":digest(&serde_json::to_vec(&got).ok()?),
            "first_ns":first,"peak_increment_B":peak,"samples_ns":samples,"ns":stats,
            "p95_1000x":stats[1][1]<=stats[0][1]/1000}))
    }
}

pub fn report(cases: Value) -> Option<Value> {
    let spec = checkpoint::ir();
    if spec["wtn"][2] != digest(include_bytes!("../../../../tests/original/checkpoint.rs")) {
        return None;
    }
    Some(
        json!({"v":1,"feature":FEATURES,"wtn":spec["wtn"],"arms":ARMS,"rows":ROWS,"pairs":PAIRS,
        "scope":"prepared_checkpoint_arithmetic_only","cases":cases,
        "program_sha256":digest(&serde_json::to_vec(&spec).ok()?),
        "source_sha256":digest(include_bytes!("checkpoint.rs")),
        "lowering_sha256":digest(include_bytes!("../../../../src/checkpoint/generated.rs")),
        "model_sha256":digest(include_bytes!("../../../../proof/ledger/checkpoint.smt2")),
        "memory_1000x":null,"rss":null,"dispatch":false,"authority":[],"promote":false,"retry":false}),
    )
}
