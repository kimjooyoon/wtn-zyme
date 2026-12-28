use super::{Agent, Digest, Result, Sha256, io, meter};
use serde_json::{Value, json};
use std::{hint::black_box, time::Instant};

const SAMPLES: u64 = 31;
const WARM: u64 = 3;
const BLOCK: u64 = 64;

fn arm(agent: &mut Agent, req: &Value, expected: &Value) -> Result<[u64; 2]> {
    let mut time = 0;
    let mut peak = None;
    for _ in 0..BLOCK {
        let base = meter::reset();
        let start = Instant::now();
        let v = agent
            .request(black_box(req))
            .map_err(|_| "lowering_compile")?;
        time += u64::try_from(start.elapsed().as_nanos())?;
        let bytes = u64::try_from(meter::peak(base))?;
        if peak.replace(bytes).is_some_and(|prev| prev != bytes) || &v != expected {
            return Err("lowering_equivalence".into());
        }
        drop(v);
        if meter::reset() != base {
            return Err("lowering_retained".into());
        }
    }
    Ok([time.div_ceil(BLOCK), peak.ok_or("lowering_peak")?])
}

pub(super) fn compare(bytes: &[u8]) -> Result<()> {
    let old: Value = serde_json::from_slice(bytes)?;
    if old.as_array().is_none_or(|a| a.len() != 5)
        || old[0] != 64
        || old[1] != 130
        || old[4] != 1048576
    {
        return Err("lowering_query".into());
    }
    let mut new = old.clone();
    new[1] = json!(132);
    let mut a = Agent::open(None).map_err(|_| "lowering_agent")?;
    let result = a.request(&old).map_err(|_| "lowering_baseline")?;
    if result[1] != 130 {
        return Err("lowering_format".into());
    }
    let mut pairs = Vec::with_capacity(SAMPLES as usize);
    for k in 0..WARM + SAMPLES {
        let order = (k + WARM) % 2;
        let [prior, candidate] = if order == 0 {
            [&old, &new]
        } else {
            [&new, &old]
        };
        let first = arm(&mut a, prior, &result)?;
        let second = arm(&mut a, candidate, &result)?;
        if k >= WARM {
            let [[t, b], [s, c]] = if order == 0 {
                [first, second]
            } else {
                [second, first]
            };
            pairs.push([k - WARM, order, t, b, s, c]);
        }
    }
    let hash = |v: &[u8]| hex::encode(Sha256::digest(v));
    let id = [
        hash(bytes),
        hash(&serde_json::to_vec(&new)?),
        hash(&serde_json::to_vec(&result)?),
    ];
    serde_json::to_writer(io::stdout().lock(), &(id, [WARM, SAMPLES, BLOCK], pairs))?;
    Ok(())
}
