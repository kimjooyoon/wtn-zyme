use super::{Discovery, PAIRS, ROWS, Value, digest, json, original, quantiles};

pub const ARMS: [&str; 3] = ["wtn", "zyme", "indexed"];
pub type Output = ([u8; 64], [u64; 3]);
pub struct Batch {
    history: Vec<[u64; 4]>,
    budget: [u64; 5],
    requests: [[u64; 7]; 64],
}

pub struct Trial {
    pub inputs: Vec<Batch>,
    pub expected: Vec<Output>,
}

impl Batch {
    fn new(serial: u64) -> Self {
        let n = [0, 1, 16, 32, 47, 62, 63, 64][(serial & 7) as usize];
        let salt = serial.wrapping_mul(0x9e3779b97f4a7c15);
        let id = |i: u64| {
            if serial & 8 == 0 {
                i
            } else {
                i.wrapping_mul(0x9e3779b97f4a7c15)
            }
        };
        let history = (1..=n)
            .map(|v| {
                [
                    id(v),
                    id(v + 100),
                    10 + v % 11,
                    if v % 4 == 0 { 0 } else { 100 },
                ]
            })
            .collect();
        let unit = [100, 106, 999, 1_000_000_000][(serial as usize / 16) % 4];
        let budget = [
            5,
            unit,
            if serial.is_multiple_of(5) {
                1000
            } else {
                u64::MAX
            },
            1 + salt % 9,
            if serial.is_multiple_of(7) {
                3000
            } else {
                u64::MAX
            },
        ];
        let requests = std::array::from_fn(|i| {
            let t = i as u64 + 1;
            let mut row = [
                id(1000 + t),
                id(2000 + t),
                10 + (t + serial) % 17,
                4,
                t,
                t,
                31,
            ];
            match salt.wrapping_add(t) % 13 {
                0 => row[0] = id(1),
                1 => row[1] = id(101),
                2 => row[6] = 95,
                3 => row[0] = id(1001),
                4 => row[1] = id(2001),
                5 => row[3] = row[2],
                _ => {}
            }
            row
        });
        Self {
            history,
            budget,
            requests,
        }
    }

    pub fn execute(&self, arm: usize) -> Option<Output> {
        match arm {
            0 => original::Original::order(&self.history, self.budget, &self.requests),
            1 => Discovery::order(&self.history, self.budget, &self.requests).ok(),
            2 => Discovery::order_indexed(&self.history, self.budget, &self.requests).ok(),
            _ => None,
        }
    }
}

impl Trial {
    pub fn new() -> Option<Self> {
        let inputs: Vec<_> = (0..(ROWS / 64) as u64).map(Batch::new).collect();
        let expected = inputs
            .iter()
            .map(|b| b.execute(0))
            .collect::<Option<Vec<_>>>()?;
        Some(Self { inputs, expected })
    }

    pub fn check(&self) -> Option<()> {
        if self.inputs.len() != self.expected.len() || self.inputs.len() * 64 != ROWS {
            return None;
        }
        for (b, &expected) in self.inputs.iter().zip(&self.expected) {
            if b.execute(1)? != expected || b.execute(2)? != expected {
                return None;
            }
        }
        Some(())
    }

    pub fn record(&self, first: [u64; 3], peaks: [u64; 3], timings: [[u64; PAIRS]; 3]) -> Value {
        let mut counts = [0u64; 4];
        let mut inputs = Vec::new();
        let mut outputs = Vec::new();
        for (b, (codes, amounts)) in self.inputs.iter().zip(&self.expected) {
            serde_json::to_writer(&mut inputs, &(&b.history, b.budget, b.requests.as_slice()))
                .unwrap();
            serde_json::to_writer(&mut outputs, &(codes.as_slice(), amounts)).unwrap();
            for &code in codes {
                counts[code as usize] += 1;
            }
        }
        let ns = timings.map(quantiles);
        json!({"feature":"wtn-zyme#reward.discovery_order","arms":ARMS,"rotation":3,
            "batches":self.inputs.len(),"width":64,"rows":ROWS,"counts":counts,
            "input_sha256":digest(&inputs),"output_sha256":digest(&outputs),
            "series_sha256":digest(include_bytes!("order.rs")),
            "model_sha256":digest(include_bytes!("../../../../proof/ledger/discovery_order.smt2")),
            "scope":"synthetic_history_load_and_ordered_projection","first_ns":first,
            "peak_increment_B":peaks,"samples_ns":timings,"ns":ns,
            "p95_1000x":ns[1][1]<=ns[0][1]/1000,"indexed_p95_1000x":ns[2][1]<=ns[0][1]/1000,"memory_1000x":null,
            "promote":false,"authority":[],"retry":false})
    }
}
