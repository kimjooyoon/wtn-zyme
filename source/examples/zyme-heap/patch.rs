use super::{
    Agent, Digest, Result, Sha256, io,
    lowering::{BLOCK, SAMPLES, WARM, block},
};
use serde_json::{Value, json};
use std::hint::black_box;

fn chain(a: &mut Agent, q: &Value, fresh: &mut Value) -> Result<Value> {
    let mut plan = a.request(black_box(q)).map_err(|_| "patch_source")?;
    fresh[3] = if q[1] == 133 { plan[4].take() } else { plan };
    let result = a.request(black_box(fresh));
    fresh[3] = Value::Null;
    Ok(result.map_err(|_| "patch_bind")?)
}

pub(super) fn compare(bytes: &[u8]) -> Result<()> {
    let (old, rev, limit): (Value, String, u64) = serde_json::from_slice(bytes)?;
    if old[1] != 130 || limit != 1048576 {
        return Err("patch_query".into());
    }
    let mut a = Agent::open(None).map_err(|_| "patch_agent")?;
    let mut fresh = json!([64, 132, rev, null, limit]);
    let arms = [
        json!([64, 133, old, 14337]),
        json!([64, 134, old, [], 8192]),
    ];
    let result = chain(&mut a, &arms[0], &mut fresh)?;
    if result[1] != 130 || old[4] == result[4] {
        return Err("patch_revision".into());
    }
    let mut pairs = Vec::with_capacity(SAMPLES as usize);
    for k in 0..WARM + SAMPLES {
        let order = (k + WARM) % 2;
        let mut out = [[0; 2]; 2];
        for arm in [order as usize, 1 - order as usize] {
            out[arm] = block(&result, || chain(&mut a, &arms[arm], &mut fresh))?;
        }
        if k >= WARM {
            let [[t, b], [s, c]] = out;
            pairs.push([k - WARM, order, t, b, s, c]);
        }
    }
    let sha = |s: &[u8]| hex::encode(Sha256::digest(s));
    let id = [sha(bytes), sha(&serde_json::to_vec(&result)?)];
    serde_json::to_writer(io::stdout().lock(), &(id, [WARM, SAMPLES, BLOCK], pairs))?;
    Ok(())
}
