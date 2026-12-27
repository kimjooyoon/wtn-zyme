use super::*;

fn readiness(v: &Value, n: usize, len: usize) -> Option<Vec<u64>> {
    if v.is_null() {
        return Some(vec![u64::MAX; len]);
    }
    let mut masks = vec![0; len];
    for interval in rows(v, 1, 4096)? {
        let [writer, start, end] = row(interval)?;
        let bit = 1u64 << (bounded(writer, 1, n as u64)? - 1);
        let start = bounded(start, 0, len as u64 - 1)?;
        let end = bounded(end, start + 1, len as u64)?;
        for mask in &mut masks[start as usize..end as usize] {
            if *mask & bit != 0 {
                return None;
            }
            *mask |= bit;
        }
    }
    Some(masks)
}

pub(super) fn audit(head: &Value, trace: &Value, ready: &Value) -> Option<Value> {
    let [writers, window] = row(head)?;
    let n = bounded(writers, 1, 64)? as usize;
    let trace = rows(trace, 1, 4096)?;
    let window = bounded(window, n as u64, trace.len() as u64)? as usize;
    let masks = readiness(ready, n, trace.len())?;
    let mut skips = vec![0; n];
    let mut peak = vec![0; n];
    let mut missed = None;
    let mut reader = false;
    for (i, (slot, mask)) in trace.iter().zip(masks).enumerate() {
        let owner = bounded(slot, 0, n as u64)? as usize;
        if owner == 0 {
            reader = true;
        } else if mask & (1 << (owner - 1)) == 0 {
            return None;
        }
        for w in 0..n {
            if owner == w + 1 || mask & (1 << w) == 0 {
                skips[w] = 0;
            } else {
                skips[w] += 1;
                peak[w] = peak[w].max(skips[w]);
                if skips[w] == window && missed.is_none() {
                    missed = Some([i + 1 - window, i + 1, w + 1, owner]);
                }
            }
        }
    }
    reader.then(|| json!([peak, missed]))
}
