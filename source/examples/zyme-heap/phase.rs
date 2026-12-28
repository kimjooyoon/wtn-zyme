use super::{Digest, Result, Sha256, io, meter};
use wtn_zyme::book::phase::{Plan, seal};
#[path = "phase/reference.rs"]
mod reference;

fn one(mut render: impl FnMut() -> Result<Vec<u8>>, expected: &[u8]) -> Result<[usize; 2]> {
    let base = meter::reset();
    let out = render()?;
    let peak = meter::peak(base);
    let held = meter::reset().checked_sub(base).ok_or("layout_debt")?;
    if std::hint::black_box(out.as_slice()) != expected || peak < held || held != out.capacity() {
        return Err("layout_bytes".into());
    }
    drop(out);
    if meter::reset() != base {
        return Err("layout_leak".into());
    }
    Ok([peak, held])
}

pub(super) fn compare(input: &[u8]) -> Result<()> {
    if input.len() > 262144 {
        return Err("layout_size".into());
    }
    let mut digest = Sha256::new();
    let mut costs = vec![];
    for row in input
        .strip_suffix(b"\n")
        .ok_or("layout_lf")?
        .split(|c| *c == 10)
    {
        if costs.len() >= 128 {
            return Err("layout_many".into());
        }
        let (last, frame): (u16, String) = serde_json::from_slice(row)?;
        let bytes = hex::decode(frame)?;
        let plan = Plan::open(&bytes, &seal(&bytes)).map_err(|_| "layout_frame")?;
        let label = |i: u16| {
            if i >= last {
                None
            } else if i.is_multiple_of(3) {
                Some("cancelled")
            } else {
                Some("offered")
            }
        };
        let before =
            || reference::original(&plan, bytes[2], 0, label).map_err(|_| "layout_old".into());
        let after = || plan.render(0, label).map_err(|_| "layout_new".into());
        let expected = before()?;
        digest.update(&expected);
        let a = one(before, &expected)?;
        let b = one(after, &expected)?;
        if one(after, &expected)? != b || one(before, &expected)? != a {
            return Err("layout_repeat".into());
        }
        costs.push([a, b]);
    }
    serde_json::to_writer(
        io::stdout().lock(),
        &(
            hex::encode(Sha256::digest(input)),
            hex::encode(digest.finalize()),
            costs,
        ),
    )?;
    Ok(())
}
