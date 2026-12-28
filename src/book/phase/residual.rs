use super::{HEAD, MAX_FRAME, Plan, R, Span, Value, WIDTH, json, post};

type Row = (u16, i32, u16, u16);
type Receipt<'a> = (
    u8,
    u8,
    (u8, u16, u16, [u16; 2]),
    usize,
    &'a str,
    &'a str,
    bool,
);

fn decode(raw: &str) -> R<Vec<u8>> {
    if !(2 * (HEAD + WIDTH)..=2 * MAX_FRAME).contains(&raw.len())
        || !raw
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
    {
        return Err((27, 3));
    }
    hex::decode(raw).map_err(|_| (27, 3))
}

impl Plan<'_> {
    fn rows(&self) -> Vec<Row> {
        self.frame[HEAD..]
            .as_chunks::<WIDTH>()
            .0
            .iter()
            .map(|b| {
                let s = Span::read(b);
                (s.start, s.step, s.len, s.weight)
            })
            .collect()
    }
}

pub fn rebind(previous: &[u8], pin: &str, mask: u8, limit: u64) -> R<Vec<u8>> {
    if previous.len() > 2 * MAX_FRAME + 256 || pin.len() != 64 || !(1..=7).contains(&mask) {
        return Err((27, 2));
    }
    post::revision(&pin.into())?;
    let (64, 112, (kind, count, visits, bounds), size, tag, encoded, false) =
        serde_json::from_slice::<Receipt<'_>>(previous).map_err(|_| (27, 0))?
    else {
        return Err((27, 0));
    };
    let bytes = decode(encoded)?;
    let p = Plan::open(&bytes, &post::revision(&tag.into())?)?;
    if bytes.len() != size
        || bytes[2] != kind
        || p.shape() != [usize::from(count), usize::from(visits)]
        || bounds != p.bounds()
    {
        return Err((31, 0));
    }
    serde_json::to_vec(&(64u8, 112u8, pin, mask, p.rows(), limit)).map_err(|_| (13, 0))
}

pub(in crate::book) fn residual(tag: &Value, raw: &Value, cap: &Value) -> R<Value> {
    let digest = post::revision(tag)?;
    let limit = cap.as_u64().ok_or((27, 4))?;
    let bytes = decode(raw.as_str().ok_or((27, 3))?)?;
    let p = Plan::open(&bytes, &digest)?;
    let rows = p.rows();
    let size = serde_json::to_vec(&rows).map_err(|_| (13, 3))?.len();
    Ok(json!([
        64,
        124,
        [bytes[2], p.shape(), p.bounds(), hex::encode(p.revision())],
        size,
        (size as u64 <= limit).then_some(rows),
        false
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Agent;
    #[test]
    fn old_frame_recovers_exact_selector_never_authority() {
        let mut a = Agent::open(None).unwrap();
        for (mask, spans) in [
            (1, json!([[0, 1, 32768, 1]])),
            (4, json!([[65535, -65535, 2, 9], [0, 0, 1, 1]])),
            (7, json!(vec![[42, 0, 1, 32]; 512])),
        ] {
            let pin = "ee".repeat(32);
            let base = a
                .request(&json!([64, 112, pin, mask, spans, 10310]))
                .unwrap();
            let previous = serde_json::to_vec(&base).unwrap();
            let new = rebind(&previous, &pin, mask as u8, 10310).unwrap();
            assert_eq!(serde_json::to_vec(&a.respond_json(&new)).unwrap(), previous);
            let other = rebind(&previous, &"cd".repeat(32), 3, 0).unwrap();
            assert_eq!(
                serde_json::from_slice::<Value>(&other).unwrap(),
                json!([64, 112, "cd".repeat(32), 3, spans, 0])
            );
            for ptr in [
                "/0", "/1", "/2/0", "/2/1", "/2/2", "/2/3/0", "/3", "/4", "/5", "/6",
            ] {
                let mut bad = base.clone();
                *bad.pointer_mut(ptr).unwrap() = json!(if ptr == "/2/3/0" { 791 } else { 0 });
                assert!(rebind(&serde_json::to_vec(&bad).unwrap(), &pin, 1, 0).is_err());
            }
            assert!(rebind(&previous, &pin, 8, 12).is_err());
            assert!(rebind(&previous, "invalid", 1, 12).is_err());
            let read = |cap: Value| json!([64, 124, base[4], base[5], cap]);
            let cost = serde_json::to_vec(&spans).unwrap().len();
            let q = read(json!(cost));
            let r = a.request(&q).unwrap();
            assert_eq!(
                r,
                json!([
                    64,
                    124,
                    [mask, [base[2][1], base[2][2]], base[2][3], pin],
                    cost,
                    spans,
                    false
                ])
            );
            assert!(a.request(&read(json!(cost - 1))).unwrap()[4].is_null());
            assert_eq!(
                base,
                a.request(&json!([64, 112, pin, mask, r[4], 10310]))
                    .unwrap()
            );
            for (rev, m) in [
                (pin.clone(), if mask == 7 { 1 } else { 7 }),
                ("cd".repeat(32), mask),
            ] {
                let next = a.request(&json!([64, 112, rev, m, r[4], 10310])).unwrap();
                assert_ne!(base[4], next[4]);
                assert!(
                    a.request(&json!([64, 124, base[4], next[5], cost]))
                        .is_err()
                );
            }
            let raw = base[5].as_str().unwrap();
            for bad in [
                Value::Null,
                json!(raw.to_ascii_uppercase()),
                json!(&raw[..raw.len() - 1]),
                json!(format!("{raw}00")),
                json!("0".repeat(MAX_FRAME * 2 + 2)),
            ] {
                assert!(a.request(&json!([64, 124, base[4], bad, 0])).is_err());
            }
            let mut invalid = hex::decode(raw).unwrap();
            invalid[2] = 0;
            assert!(
                a.request(&json!([
                    64,
                    124,
                    hex::encode(super::super::seal(&invalid)),
                    hex::encode(invalid),
                    cost
                ]))
                .is_err()
            );
        }
    }
}
