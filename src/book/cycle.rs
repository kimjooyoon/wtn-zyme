use super::{MAX_EVENTS, R, Value, held, json, post};

const TAG: u8 = 77;
const VERSION: u8 = 1;
const HEADER: usize = 5;
pub(super) const WIDTH: usize = 5;
const MAX_PERIOD: usize = u8::MAX as usize + 1;
const _: () = assert!(MAX_EVENTS == u16::MAX as usize + 1);
pub const MAX_BYTES: usize = HEADER + WIDTH * MAX_PERIOD;

pub(super) fn encode_key((actor, cursor): (u16, Option<u16>)) -> [u8; WIDTH] {
    let [a, b] = actor.to_le_bytes();
    let [c, d] = cursor.unwrap_or_default().to_le_bytes();
    [a, b, u8::from(cursor.is_some()), c, d]
}

pub(super) fn decode_key([a, b, present, c, d]: [u8; WIDTH]) -> (u16, Option<u16>) {
    (
        u16::from_le_bytes([a, b]),
        (present == 1).then_some(u16::from_le_bytes([c, d])),
    )
}

pub(super) fn valid_key(row: &[u8; WIDTH]) -> bool {
    matches!(row, [_, _, 0, 0, 0] | [_, _, 1, _, _])
}

#[derive(Clone, Copy, Debug)]
pub struct Cycle<'a> {
    count: usize,
    pattern: &'a [[u8; WIDTH]],
}

impl<'a> Cycle<'a> {
    pub fn parse(bytes: &'a [u8]) -> R<Self> {
        let [TAG, VERSION, lo, hi, last, body @ ..] = bytes else {
            return Err((9, 0));
        };
        let count = usize::from(u16::from_le_bytes([*lo, *hi])) + 1;
        let period = usize::from(*last) + 1;
        if period > count {
            return Err((4, 4));
        }
        let (pattern, rest) = body.as_chunks::<WIDTH>();
        if pattern.len() != period || !rest.is_empty() {
            return Err((25, pattern.len()));
        }
        for (i, row) in pattern.iter().enumerate() {
            if !valid_key(row) {
                return Err((27, i));
            }
        }
        Ok(Self { count, pattern })
    }

    pub fn period(self) -> usize {
        self.pattern.len()
    }

    pub fn queries(self) -> impl ExactSizeIterator<Item = (u16, Option<u16>)> + Clone + 'a {
        (0..self.count).map(move |i| decode_key(self.pattern[i % self.period()]))
    }
}

pub(super) fn compile(count: &Value, pattern: &Value) -> R<Value> {
    let (n, p, frame) = encode(count, pattern)?;
    Ok(json!([64, TAG, n, p, hex::encode(frame)]))
}

pub(super) fn route(count: &Value, pattern: &Value) -> R<Value> {
    let (n, p, frame) = encode(count, pattern)?;
    let chosen = if super::period::selects(n, p) {
        98
    } else {
        TAG
    };
    Ok(json!([64, 98, chosen, n, p, hex::encode(frame), false]))
}

fn encode(count: &Value, pattern: &Value) -> R<(usize, usize, Vec<u8>)> {
    let n = count.as_u64().ok_or((27, 2))?;
    if !(1..=MAX_EVENTS as u64).contains(&n) {
        return Err((4, 2));
    }
    let rows = pattern.as_array().ok_or((27, 3))?;
    let p = rows.len();
    if !(1..=MAX_PERIOD.min(n as usize)).contains(&p) {
        return Err((4, 3));
    }
    let [lo, hi] = ((n - 1) as u16).to_le_bytes();
    let mut frame = Vec::with_capacity(HEADER + WIDTH * p);
    frame.extend([TAG, VERSION, lo, hi, (p - 1) as u8]);
    for (i, row) in rows.iter().enumerate() {
        frame.extend(encode_key(held::query(row, i)?));
    }
    Ok((n as usize, p, frame))
}

pub(super) fn infer(queries: &Value) -> R<Value> {
    let plan = post::plan_reads(&json!(2), queries)?;
    let compact = &plan[2];
    compile(&compact[1], &compact[2])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Agent;

    fn frame(reply: &Value) -> Vec<u8> {
        let [op, tag, count, period, hex] = reply.as_array().unwrap().as_slice() else {
            panic!("cycle response");
        };
        assert_eq!((op, tag), (&json!(64), &json!(77)));
        let bytes = hex::decode(hex.as_str().unwrap()).unwrap();
        assert_eq!(hex::encode(&bytes), hex.as_str().unwrap());
        let cycle = Cycle::parse(&bytes).unwrap();
        assert_eq!(cycle.queries().len(), count.as_u64().unwrap() as usize);
        assert_eq!(cycle.period(), period.as_u64().unwrap() as usize);
        assert_eq!(bytes.len(), 5 + 5 * cycle.period());
        assert_eq!(cycle.pattern.as_ptr().cast::<u8>(), bytes[5..].as_ptr());
        bytes
    }

    #[test]
    fn explicit_little_endian_cursor_presence_and_odd_tail() {
        let mut agent = Agent::open(None).unwrap();
        let q = json!([64, 77, 5, [[4660], [65535, 0], [258, 43981]]]);
        let reply = agent.request(&q).unwrap();
        assert_eq!(
            reply,
            json!([64, 77, 5, 3, "4d010400023412000000ffff010000020101cdab"])
        );
        let bytes = frame(&reply);
        let cycle = Cycle::parse(&bytes).unwrap();
        let mut rows = cycle.queries();
        assert_eq!(rows.next(), Some((4660, None)));
        assert_eq!(rows.len(), 4);
        let tail = rows.clone();
        assert_eq!(rows.nth(1), Some((258, Some(43981))));
        assert_eq!(rows.len(), 2);
        assert!(tail.eq(cycle.queries().skip(1)));
        let mut text = String::new();
        for row in cycle.queries() {
            post::question(&mut text, row).unwrap();
        }
        assert_eq!(
            text,
            "balance a4660\nbalance a65535 c0\nbalance a258 c43981\nbalance a4660\nbalance a65535 c0\n"
        );
    }

    #[test]
    fn full_header_ranges_and_one_entry_frame() {
        assert_eq!(MAX_BYTES, 1285);
        let mut agent = Agent::open(None).unwrap();
        let one = agent.request(&json!([64, 77, 1, [[0]]])).unwrap();
        assert_eq!(one, json!([64, 77, 1, 1, "4d010000000000000000"]));
        let input: Vec<_> = (0..=255u16).map(|i| [i * 257, u16::MAX - i]).collect();
        let bytes = frame(&agent.request(&json!([64, 77, 65536, input])).unwrap());
        assert_eq!(bytes.len(), MAX_BYTES);
        assert_eq!(&bytes[..5], &[77, 1, 255, 255, 255]);
        let cycle = Cycle::parse(&bytes).unwrap();
        assert_eq!(cycle.period(), 256);
        assert_eq!(cycle.queries().len(), 65536);
        assert!(cycle.queries().eq((0..65536).map(|i| {
            let [actor, cursor] = input[i % 256];
            (actor, Some(cursor))
        })));
        let plain = agent.request(&json!([64, 77, input])).unwrap();
        assert_eq!(plain[2], 256);
        assert_eq!(plain[3], 256);
        assert_eq!(&frame(&plain)[4..], &bytes[4..]);
    }

    #[test]
    fn parser_checks_final_record_before_iteration_and_consumes_every_byte() {
        let pattern = json!(vec![[1]; 256]);
        let bytes = frame(&compile(&json!(65536), &pattern).unwrap());
        for n in 0..bytes.len() {
            assert!(Cycle::parse(&bytes[..n]).is_err(), "length {n}");
        }
        for extra in 1..=6 {
            let mut longer = bytes.clone();
            longer.resize(bytes.len() + extra, 0);
            assert!(Cycle::parse(&longer).is_err());
        }
        for (at, value) in [
            (0, 76),
            (1, 2),
            (4, 254),
            (MAX_BYTES - 2, 1),
            (MAX_BYTES - 1, 1),
        ] {
            let mut changed = bytes.clone();
            changed[at] = value;
            assert!(Cycle::parse(&changed).is_err());
        }
        for flag in 2..=255 {
            let mut changed = bytes.clone();
            changed[MAX_BYTES - 3] = flag;
            assert_eq!(Cycle::parse(&changed).unwrap_err(), (27, 255));
        }
        let mut unused = bytes;
        unused[2..4].copy_from_slice(&254u16.to_le_bytes());
        assert!(Cycle::parse(&unused).is_err());
        let mut short = frame(&compile(&json!(2), &json!([[1], [2]])).unwrap());
        short[4] = 0;
        assert!(Cycle::parse(&short).is_err());
    }

    #[test]
    fn explicit_period_is_preserved_and_inference_uses_the_shortest_exact_prefix() {
        let mut agent = Agent::open(None).unwrap();
        let redundant = agent
            .request(&json!([64, 77, 7, [[9], [9, 0], [9], [9, 0]]]))
            .unwrap();
        let raw = json!([[9], [9, 0], [9], [9, 0], [9], [9, 0], [9]]);
        let inferred = agent.request(&json!([64, 77, raw])).unwrap();
        assert_eq!(redundant[3], 4);
        assert_eq!(inferred[3], 2);
        let a = frame(&redundant);
        let b = frame(&inferred);
        assert!(
            Cycle::parse(&a)
                .unwrap()
                .queries()
                .eq(Cycle::parse(&b).unwrap().queries())
        );
        let previous = agent.request(&json!([64, 2, raw])).unwrap();
        assert_eq!(previous[2], json!([2, 7, [[9], [9, 0]]]));
        let atoms = [json!([9]), json!([9, 0]), json!([65535, 65535])];
        for n in 1..=6 {
            for mut word in 0..3usize.pow(n) {
                let rows: Vec<_> = (0..n)
                    .map(|_| {
                        let q = atoms[word % 3].clone();
                        word /= 3;
                        q
                    })
                    .collect();
                let p = (1..=rows.len())
                    .find(|&p| (p..rows.len()).all(|i| rows[i] == rows[i % p]))
                    .unwrap();
                let response = agent.request(&json!([64, 77, rows])).unwrap();
                assert_eq!(
                    response,
                    agent.request(&json!([64, 77, n, &rows[..p]])).unwrap()
                );
                let encoded = frame(&response);
                let observed = Cycle::parse(&encoded).unwrap();
                assert!(
                    observed
                        .queries()
                        .eq(rows.iter().map(|r| held::query(r, 0).unwrap()))
                );
            }
        }
    }

    #[test]
    fn raw_maximum_cannot_hide_a_divergence_at_the_last_cursor() {
        let mut agent = Agent::open(None).unwrap();
        let pattern = json!([[9], [9, 0], [9]]);
        let raw = Value::Array((0..MAX_EVENTS).map(|i| pattern[i % 3].clone()).collect());
        let mut input = json!([64, 77, raw]);
        assert_eq!(
            agent.request(&input).unwrap(),
            agent.request(&json!([64, 77, 65536, pattern])).unwrap()
        );
        input[2][MAX_EVENTS - 1] = json!([9, 65535]);
        assert!(agent.request(&input).is_err());
        input[2][MAX_EVENTS - 1] = json!([9, 65536]);
        assert_eq!(agent.request(&input).unwrap_err(), (27, MAX_EVENTS - 1));
        input[2][MAX_EVENTS - 1] = json!([9]);
        input[2].as_array_mut().unwrap().push(json!([9]));
        assert!(agent.request(&input).is_err());
    }

    #[test]
    fn dispatch_rejects_empty_oversize_or_malformed_inputs_in_both_forms() {
        let mut agent = Agent::open(None).unwrap();
        let too_many: Vec<_> = (0..257).map(|i| [i]).collect();
        for bad in [
            json!([64, 77]),
            json!([64, 77, 0, [[0]]]),
            json!([64, 77, -1, [[1]]]),
            json!([64, 77, 65537, [[1]]]),
            json!([64, 77, 1.0, [[1]]]),
            json!([64, 77, 1, [[1], [1]]]),
            json!([64, 77, 1, [[1]], 0]),
            json!([64, 77, 257, vec![[1]; 257]]),
            json!([64, 77, too_many]),
        ] {
            assert!(agent.request(&bad).is_err(), "{bad}");
        }
        for rows in [
            json!(null),
            json!([]),
            json!([[]]),
            json!([1]),
            json!([[1, 2, 3]]),
            json!([[1], [-1]]),
            json!([[1], [65536]]),
            json!([[1], [0, 65536]]),
            json!([[1, null]]),
            json!([[1, "0"]]),
            json!([[0, 1.0]]),
            json!([[true]]),
        ] {
            assert!(agent.request(&json!([64, 77, rows])).is_err());
            assert!(agent.request(&json!([64, 77, 2, rows])).is_err());
        }
    }
}
