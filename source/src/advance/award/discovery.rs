use super::series::{PAIRS, ROWS, digest, quantiles};
use serde_json::{Value, json};
use wtn_zyme::Discovery;
#[path = "order.rs"]
pub mod order;
#[path = "../../../../tests/original/discovery.rs"]
pub mod original;

pub const HISTORY: [usize; 4] = [0, 32, 64, 31];
pub type Request = [u64; 12];
pub type Answer = [u64; 4];

pub struct Case {
    pub history: Vec<Answer>,
    pub rows: Vec<Request>,
    pub expected: Vec<Answer>,
}

impl Case {
    pub fn new(n: usize) -> Option<Self> {
        let history: Vec<_> = (0..n as u64)
            .map(|i| {
                if n == 31 {
                    let key = (i + 1).wrapping_mul(0x9e3779b97f4a7c15);
                    [key, key.rotate_left(33), 300 + i % 5, 100]
                } else {
                    [100 + i, 200 + i, 300 + i, 100]
                }
            })
            .collect();
        let wtn = original::Original::prepare(&history)?;
        let rows: Vec<_> = (0..ROWS as u64)
            .map(|i| {
                let value = i.wrapping_mul(0x9e3779b97f4a7c15).rotate_left(13);
                let unit = match i % 11 {
                    0 => 100,
                    1 => 106,
                    2 => 1_000_000_000,
                    _ => value % 99999 + 2,
                };
                let cost = n as u64 * 100 + unit;
                let mut row = [i + 1024, i + 2048, 3, 4, 7, 7, 31, 5, unit, cost, 1, cost];
                if n != 0 {
                    let j = (value >> 32) % (n as u64);
                    match value % 13 {
                        0 => row[0] = history[j as usize][0],
                        1 => row[1] = history[j as usize][1],
                        2 => row[2] = history[j as usize][2],
                        3 => row[3] = 3,
                        4 => row[6] |= 64,
                        5 => row[9] -= 1,
                        6 => row[11] -= 1,
                        7 => row[5] = 8,
                        _ => {}
                    }
                }
                row
            })
            .collect();
        let expected = rows.iter().map(|x| wtn.check(*x)).collect();
        Some(Self {
            history,
            rows,
            expected,
        })
    }

    pub fn check(&self) -> Option<()> {
        let z = Discovery::prepare(&self.history).ok()?;
        let mut generic = Discovery::interpreted(&self.history).ok()?;
        for (&x, &y) in self.rows.iter().zip(&self.expected) {
            if z.check(x).ok()? != y || generic(x).ok()? != y {
                return None;
            }
        }
        Some(())
    }

    pub fn record(
        &self,
        setup: [[u64; 3]; 3],
        first: [u64; 3],
        peak: [u64; 3],
        samples: [[u64; PAIRS]; 3],
    ) -> Value {
        let stats = samples.map(quantiles);
        let mut totals = [0; 4];
        for row in &self.expected {
            totals[row[0] as usize] += 1;
        }
        json!({
            "history":self.history.len(),"count_by_decision":totals,
            "input_sha256":digest(&serde_json::to_vec(&(&self.history,&self.rows)).unwrap()),
            "output_sha256":digest(&serde_json::to_vec(&self.expected).unwrap()),
            "prepare_ns_peak_held":setup,"first_ns":first,"peak_increment_B":peak,
            "samples_ns":samples,"ns":stats,
            "p95_1000x": super::series::speed_target(stats),"memory_1000x":null
        })
    }
}

pub fn report(rows: Value, order: Value) -> Value {
    let program = wtn_zyme::discovery_ir();
    json!({
        "feature":"wtn-zyme#reward.discovery_check","arms":["wtn","kernel","aot"],
        "n":ROWS,"pairs":PAIRS,"stats":["p50","p95","max"],"rotation":3,
        "aot_sha256":digest(include_bytes!("../../../../src/award/project.rs")),
        "index_sha256":digest(include_bytes!("../../../../src/award/index.rs")),"order":order,
        "unit":"prepared_projection_ns","shared_input_output_B":ROWS*16*8,
        "wtn":program["wtn"],"program_sha256":digest(&serde_json::to_vec(&program).unwrap()),
        "model_sha256":digest(include_bytes!("../../../../proof/ledger/discovery.smt2")),
        "series_sha256":digest(include_bytes!("discovery.rs")),
        "adapter_sha256":digest(include_bytes!("../../../../tests/original/discovery.rs")),
        "cases":rows,"scope":"synthetic_admission_only","authority":[],"retry":false,"promote":false
    })
}
