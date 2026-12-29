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

pub(super) fn compare(bytes: &[u8], refresh: bool) -> Result<()> {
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
    let next = json!([64, 139, old, rev, limit]);
    let mut timed = Vec::new();
    let mut pairs = Vec::with_capacity(SAMPLES as usize);
    for k in 0..WARM + SAMPLES {
        let order = (k + WARM) % 2;
        let mut out = [[0; 2]; 3];
        let order_of_arms = if order == 0 { [0, 1, 2] } else { [2, 1, 0] };
        for arm in order_of_arms {
            if arm < 2 {
                out[arm] = block(&result, || chain(&mut a, &arms[arm], &mut fresh))?;
            } else if refresh {
                out[arm] = block(&result, || {
                    a.request(black_box(&next))
                        .map_err(|_| "refresh_compile".into())
                })?;
            }
        }
        if k >= WARM {
            let [[t, b], [s, c], [u, h]] = out;
            if refresh {
                timed.push([k - WARM, order, u, h]);
            }
            pairs.push([k - WARM, order, t, b, s, c]);
        }
    }
    let sha = |s: &[u8]| hex::encode(Sha256::digest(s));
    let id = [sha(bytes), sha(&serde_json::to_vec(&result)?)];
    let data = (id, [WARM, SAMPLES, BLOCK], pairs);
    if refresh {
        serde_json::to_writer(io::stdout().lock(), &(data, timed))?;
    } else {
        serde_json::to_writer(io::stdout().lock(), &data)?;
    }
    Ok(())
}
