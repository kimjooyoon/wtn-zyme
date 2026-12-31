use super::{IDS, Index, NAMES, OPS, PARTS, Result, Value, json};

pub(super) const FILE: &str = "wtn-zyme/source/src/advance/repeat/batch/cost.rs";

#[derive(Default)]
struct Sample {
    ns: [u64; 2],
    peak: [u64; 2],
    compile: Option<u64>,
}

#[derive(Default)]
pub(in crate::advance::repeat) struct BatchCosts([[Sample; 2]; 2]);

impl BatchCosts {
    pub(super) fn record(&mut self, part: usize, run: usize, m: &Value) -> Result<()> {
        let sample = &mut self.0[part][run];
        for (i, key) in ["baseline", "candidate"].into_iter().enumerate() {
            sample.ns[i] = m[key][0][2]
                .as_u64()
                .filter(|&n| n > 0)
                .ok_or("batch_p95")?;
            sample.peak[i] = m[key][1][4]
                .as_u64()
                .filter(|&n| n > 0)
                .ok_or("batch_peak")?;
        }
        Ok(())
    }
    pub(super) fn compile(&mut self, part: usize, run: usize, ns: &Value) -> Result<()> {
        self.0[part][run].compile = Some(ns.as_u64().filter(|&n| n > 0).ok_or("batch_setup")?);
        Ok(())
    }
}

pub(super) fn request(args: &[Value]) -> Option<(usize, usize)> {
    let [key, op, part] = args else {
        return None;
    };
    if key != "cost" {
        return None;
    }
    let op = op.as_u64()?;
    Some((
        OPS.iter().position(|&n| n == op)?,
        PARTS.iter().position(|&p| part == p)?,
    ))
}

pub(super) fn page(index: &Index, arm: usize, part: usize) -> Option<Vec<Value>> {
    let card = &index.series[2][IDS[arm]];
    let pair = &card.batch.as_ref()?.0[part];
    let prepared = OPS[arm] != 138;
    let mut out = vec![
        json!([
            "observed",
            OPS[arm],
            NAMES[arm],
            PARTS[part],
            if prepared {
                "prepared"
            } else {
                "identical_stdin"
            },
            crate::plan::MIN_PAIRS
        ]),
        json!([
            "run",
            "attempt",
            "p95_ns_wtn_zyme",
            "max_peak_B_wtn_zyme",
            "compile_ns",
            "estimated_once_ns",
            "p95_1000x",
            "estimated_once_1000x"
        ]),
    ];
    for (k, sample) in pair.iter().enumerate() {
        if prepared != sample.compile.is_some()
            || sample.ns.contains(&0)
            || sample.peak.contains(&0)
        {
            return None;
        }
        let run = &index.proof[3 + k];
        let [wt, zy] = sample.ns;
        let reaches = |n: u64| u128::from(n) * 1000 <= u128::from(wt);
        let once = sample.compile.and_then(|ns| ns.checked_add(zy));
        out.push(json!([
            run[0].as_u64()?,
            run[1].as_u64()?,
            sample.ns,
            sample.peak,
            sample.compile,
            once,
            reaches(zy),
            once.map(reaches)
        ]));
    }
    out.extend([
        json!([
            "selection",
            card.reason(),
            "gated_1000x_ns_B",
            card.thousand(),
            "no_dispatch"
        ]),
        json!(["work", ["replicate", "ledger", IDS[arm]]]),
        json!(["work", ["replicate", "source"]]),
    ]);
    Some(out)
}
