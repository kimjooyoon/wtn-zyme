use super::{Agent, Digest, Result, Sha256, io, meter};
use serde_json::{Value, json};
use std::{hint::black_box, time::Instant};
use wtn_zyme::book::phase::MAX_FRAME;

fn materialize(a: &mut Agent, bytes: &[u8]) -> Result<Vec<u8>> {
    let frame = serde_json::from_slice::<Value>(bytes)?;
    Ok(serde_json::to_vec(&a.respond(Ok(frame)))?)
}

fn direct(a: &mut Agent, bytes: &[u8]) -> Result<Vec<u8>> {
    Ok(serde_json::to_vec(&a.respond_json(bytes))?)
}

type Call = fn(&mut Agent, &[u8]) -> Result<Vec<u8>>;
fn point(
    a: &mut Agent,
    call: impl FnOnce(&mut Agent, &[u8]) -> Result<Vec<u8>>,
    input: &[u8],
    expected: &[u8],
) -> Result<[u64; 2]> {
    let base = meter::reset();
    let begin = Instant::now();
    let actual = call(a, black_box(input))?;
    let ns = begin.elapsed().as_nanos().try_into()?;
    let peak = meter::peak(base);
    if ns == 0 || peak < actual.capacity() || actual != expected {
        return Err("phase_compile_bytes".into());
    }
    drop(actual);
    if meter::reset() != base {
        return Err("phase_compile_leak".into());
    }
    Ok([ns, peak.try_into()?])
}

fn sample(row: &[u8]) -> Result<Value> {
    let q: Value = serde_json::from_slice(row)?;
    if q[0] != 64
        || q[1] != 112
        || q[4][0] != 123
        || q[5] != MAX_FRAME * 2
        || q[4][1].as_array().is_none_or(|x| {
            x.is_empty()
                || x.len() > 32768
                || x.iter().any(|i| i.as_u64().is_none_or(|n| n > 65535))
        })
    {
        return Err("phase_wire_input".into());
    }
    let mask = u8::try_from(q[3].as_u64().ok_or("mask")?)?;
    let pin = q[2].as_str().ok_or("pin")?.to_owned();
    drop(q);
    let prepare = |_: &mut Agent, prior: &[u8]| -> Result<Vec<u8>> {
        wtn_zyme::book::phase::rebind(prior, &pin, mask, (MAX_FRAME * 2) as u64)
            .map_err(|_| "phase_rebind".into())
    };
    let mut a = Agent::open(None).map_err(|_| "phase_compile_agent")?;
    let expected = materialize(&mut a, row)?;
    let compact = prepare(&mut a, &expected)?;
    let mut first = vec![];
    let mut reuse = vec![];
    let mut setup = vec![];
    for j in 0..34u64 {
        let order = (j + 3) % 2;
        let calls = [
            (materialize as Call, row),
            (direct, row),
            (direct, &compact[..]),
        ];
        let mut costs = [[0; 2]; 3];
        for k in if order == 0 { [0, 1, 2] } else { [2, 1, 0] } {
            let (f, bytes) = calls[k];
            costs[k] = point(&mut a, f, bytes, &expected)?;
        }
        let prep = point(&mut a, prepare, &expected, &compact)?;
        if j < 3 {
            continue;
        }
        let [[a, b], [c, d], [e, f]] = costs;
        first.push([j - 3, order, a, b, c, d]);
        reuse.push([j - 3, order, c, d, e, f]);
        setup.push(prep);
    }
    let fingerprint = |b: &[u8]| hex::encode(Sha256::digest(b));
    Ok(json!([
        [
            fingerprint(row),
            fingerprint(&expected),
            fingerprint(&compact),
            row.len(),
            expected.len(),
            compact.len()
        ],
        first,
        reuse,
        setup
    ]))
}

pub(super) fn measure(bytes: &[u8]) -> Result<()> {
    let rows: Vec<_> = bytes
        .strip_suffix(b"\n")
        .ok_or("phase_wire_lf")?
        .split(|b| *b == 10)
        .collect();
    if rows.len() != 4 || bytes.len() > 1 << 20 {
        return Err("phase_wire_size".into());
    }
    let reports = rows.into_iter().map(sample).collect::<Result<Vec<_>>>()?;
    serde_json::to_writer(io::stdout().lock(), &reports)?;
    Ok(())
}
