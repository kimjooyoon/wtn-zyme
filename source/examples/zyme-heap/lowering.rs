use super::{Agent, Digest, Result, Sha256, io, meter};
use serde_json::{Value, json};
use std::{hint::black_box, time::Instant};

pub(super) const SAMPLES: u64 = 31;
pub(super) const WARM: u64 = 3;
pub(super) const BLOCK: u64 = 64;

fn arm(agent: &mut Agent, req: &Value, expected: &Value) -> Result<[u64; 2]> {
    block(expected, || {
        agent
            .request(black_box(req))
            .map_err(|_| "lowering_compile".into())
    })
}

pub(super) fn block(expected: &Value, mut run: impl FnMut() -> Result<Value>) -> Result<[u64; 2]> {
    let mut time = 0;
    let mut peak = None;
    for _ in 0..BLOCK {
        let base = meter::reset();
        let start = Instant::now();
        let v = run()?;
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

fn setup(agent: &mut Agent, old: &Value) -> Result<(Value, Value)> {
    let query = json!([64, 133, old[3], 14337]);
    let answer = agent.request(&query).map_err(|_| "minimum_input")?;
    if !answer[4].is_array() || answer[5] != false {
        return Err("minimum_plan".into());
    }
    let mut samples = Vec::with_capacity(SAMPLES as usize);
    for i in 0..WARM + SAMPLES {
        let base = meter::reset();
        let start = Instant::now();
        let v = agent
            .request(black_box(&query))
            .map_err(|_| "minimum_compile")?;
        let ns = u64::try_from(start.elapsed().as_nanos())?;
        let peak = u64::try_from(meter::peak(base))?;
        if v != answer {
            return Err("minimum_changed".into());
        }
        drop(v);
        if base != meter::reset() {
            return Err("minimum_retained".into());
        }
        if i >= WARM {
            samples.push([ns, peak])
        }
    }
    let hash = hex::encode(Sha256::digest(serde_json::to_vec(&answer)?));
    Ok((
        json!([64, 130, old[2], answer[4], old[4]]),
        json!([hash, samples]),
    ))
}

pub(super) fn compare(bytes: &[u8], minimize: bool) -> Result<()> {
    let old: Value = serde_json::from_slice(bytes)?;
    if old.as_array().is_none_or(|a| a.len() != 5)
        || old[0] != 64
        || old[1] != 130
        || old[4] != 1048576
    {
        return Err("lowering_query".into());
    }
    let mut a = Agent::open(None).map_err(|_| "lowering_agent")?;
    let (new, extra) = if minimize {
        setup(&mut a, &old)?
    } else {
        let mut new = old.clone();
        new[1] = json!(132);
        (new, Value::Null)
    };
    let result = a.request(&old).map_err(|_| "lowering_baseline")?;
    if result[1] != 130 {
        return Err("lowering_format".into());
    }
    let mut pairs = Vec::with_capacity(SAMPLES as usize);
    let mut direct = Vec::new();
    let mut pipe = new.clone();
    pipe[1] = json!(132);
    for k in 0..WARM + SAMPLES {
        let order = (k + WARM) % 2;
        let mut sequence = [0, 1, 2];
        if minimize && k % 4 >= 2 {
            sequence.swap(1, 2)
        }
        let sequence = &mut sequence[..2 + usize::from(minimize)];
        if order != 0 {
            sequence.reverse()
        }
        let mut points = [[0; 2]; 3];
        for &index in sequence.iter() {
            points[index] = arm(&mut a, [&old, &new, &pipe][index], &result)?;
        }
        if k >= WARM {
            let [[t, b], [s, c], [u, d]] = points;
            pairs.push([k - WARM, order, t, b, s, c]);
            if minimize {
                direct.push([k - WARM, order, t, b, u, d])
            }
        }
    }
    let hash = |v: &[u8]| hex::encode(Sha256::digest(v));
    let id = [
        hash(bytes),
        hash(&serde_json::to_vec(&new)?),
        hash(&serde_json::to_vec(&result)?),
    ];
    let mut raw = json!([id, [WARM, SAMPLES, BLOCK], pairs]);
    if minimize {
        raw[0]
            .as_array_mut()
            .unwrap()
            .push(json!(hash(&serde_json::to_vec(&pipe)?)));
        raw.as_array_mut().unwrap().extend([extra, json!(direct)])
    }
    serde_json::to_writer(io::stdout().lock(), &raw)?;
    Ok(())
}
