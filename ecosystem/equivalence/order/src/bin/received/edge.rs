use super::{R, Value, earn, policy, take};
use std::ops::Range;

pub(super) const SPEC: &[u8] = include_bytes!("../../../received.edge.json");
pub(super) const CODE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/17"));

pub(super) enum Selection {
    Counts(Vec<u8>),
    Rows(Range<usize>),
}

pub(super) fn selector(data: &mut &[u8], n: usize) -> R<u8> {
    let select = take(data, 1)?[0];
    if usize::from(select) >= n + 2 {
        return Err((26, usize::from(select) - 2));
    }
    Ok(select)
}

pub(super) fn select(
    mode: u8,
    first: u64,
    n: usize,
    earned: u64,
    start: u64,
    step: u64,
) -> R<Selection> {
    let spec: Value = serde_json::from_slice(SPEC).map_err(|_| (27, 0))?;
    if spec["base"][1] != deals::hash(earn::cost::SPEC) || spec["external_evidence"] != 0 {
        return Err((31, 2));
    }
    let plan = policy(&spec, CODE, 4, 5)?;
    let mut kernel = plan.kernel()?;
    let n = n as u64;
    let &[positive, zero, negative, begin, end] = kernel.apply(&[earned, start, step, n])? else {
        return Err((26, 0));
    };
    if begin >= end
        || end > n
        || end - begin > 3
        || zero > 1
        || positive
            .checked_add(zero)
            .and_then(|v| v.checked_add(negative))
            != Some(n)
    {
        return Err((26, 0));
    }
    if mode >= 2 {
        let i = usize::from(mode) - 2;
        if i >= n as usize {
            return Err((26, i));
        }
        return Ok(Selection::Rows(i..i + 1));
    }
    if mode == 1 {
        return Ok(Selection::Rows(begin as usize..end as usize));
    }
    let body = [17, first, n, earned, positive, zero, negative, 0];
    let mut bytes = Vec::with_capacity(32);
    bytes.extend([0; 4]);
    rmp_serde::encode::write(&mut bytes, &body).map_err(|_| (27, 0))?;
    let len = (bytes.len() - 4) as u32;
    bytes[..4].copy_from_slice(&len.to_le_bytes());
    Ok(Selection::Counts(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering;

    #[test]
    fn crossings() {
        let spec: Value = serde_json::from_slice(SPEC).unwrap();
        let plan = policy(&spec, CODE, 4, 5).unwrap();
        let mut kernel = plan.kernel().unwrap();
        let limit = 256_000_000_000u64;
        let mut checked = 0;
        for n in 1..=128u64 {
            let max_step = limit.checked_div(n - 1).unwrap_or_default();
            for (start, step) in [(0, 1), (17, 2), (0, max_step), (limit - 37 * (n - 1), 37)] {
                let step = if n == 1 { 0 } else { step };
                for k in 0..n {
                    let value = start + step * k;
                    for earned in [value.saturating_sub(1), value, (value + 1).min(limit)] {
                        let mut p = 0;
                        let mut z = 0;
                        let mut m = 0;
                        let mut low = n;
                        let mut end = 0;
                        for i in 0..n {
                            let cost = start + i * step;
                            match earned.cmp(&cost) {
                                Ordering::Greater => {
                                    p += 1;
                                    low = i;
                                    end = i + 1;
                                }
                                Ordering::Equal => {
                                    z += 1;
                                    low = low.min(i);
                                    end = i + 1;
                                }
                                Ordering::Less => {
                                    m += 1;
                                    if m == 1 {
                                        low = low.min(i);
                                        end = i + 1;
                                    }
                                }
                            }
                        }
                        let args = [earned, start, step, n];
                        assert_eq!(
                            kernel.apply(&args).unwrap(),
                            [p, z, m, low, end],
                            "{args:?}"
                        );
                        checked += 1;
                    }
                }
            }
        }
        assert_eq!(checked, 99072);
    }

    #[test]
    fn selections() {
        for n in 1..=128 {
            for mode in 0..=255u8 {
                let slot = [mode];
                let mut raw = slot.as_slice();
                let parsed = selector(&mut raw, n);
                assert!(raw.is_empty());
                if usize::from(mode) < n + 2 {
                    assert_eq!(parsed, Ok(mode));
                } else {
                    assert_eq!(parsed, Err((26, usize::from(mode) - 2)));
                }
            }
        }
        assert_eq!(selector(&mut &[][..], 128), Err((27, 0)));
        let id = (1 << 53) - 128;
        let Selection::Counts(bytes) = select(0, id, 128, 114, 0, 1).unwrap() else {
            panic!()
        };
        assert_eq!(bytes[..4], ((bytes.len() - 4) as u32).to_le_bytes());
        assert_eq!(
            rmp_serde::from_slice::<[u64; 8]>(&bytes[4..]).unwrap(),
            [17, id, 128, 114, 114, 1, 13, 0]
        );
        for (mode, range) in [(1, 113..116), (2, 0..1), (129, 127..128)] {
            let Selection::Rows(rows) = select(mode, id, 128, 114, 0, 1).unwrap() else {
                panic!()
            };
            assert_eq!(rows, range);
        }
    }
}
