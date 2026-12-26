use super::{Plan, R, Session, Value, Write, policy, take};

pub(crate) const SPEC: &[u8] = include_bytes!("../../../received.sequence.json");
pub(crate) const CODE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/25"));

const ID: &[u8] = br#"{"id":"#;
const RESULT: &[u8] = br#","jsonrpc":"2.0","result":"#;

pub(super) struct Replies<'a>(Vec<&'a [u8]>);

impl<'a> Replies<'a> {
    fn index(bytes: &'a [u8], first: u64) -> R<Self> {
        let mut tails = Vec::new();
        for (i, line) in bytes.split_inclusive(|&b| b == b'\n').enumerate() {
            let id = (first + i as u64).to_string();
            let tail = line
                .strip_prefix(ID)
                .and_then(|s| s.strip_prefix(id.as_bytes()))
                .filter(|s| s.starts_with(RESULT) && s.ends_with(b"}\n"))
                .ok_or((27, i))?;
            tails.push(tail);
        }
        if tails.is_empty() || tails.len() > 130 {
            return Err((4, 0));
        }
        Ok(Self(tails))
    }

    pub(super) fn render(&self, first: u64, out: &mut Vec<u8>) -> R<()> {
        for (i, tail) in self.0.iter().enumerate() {
            out.extend_from_slice(ID);
            serde_json::to_writer(&mut *out, &(first + i as u64)).map_err(|_| (27, i))?;
            out.extend_from_slice(tail);
            if out.len() > 1 << 18 {
                return Err((4, i));
            }
        }
        Ok(())
    }
}

pub(super) struct Sequence {
    extra: u8,
    action: u8,
    plan: Plan,
}

impl Sequence {
    pub(super) fn decode(data: &mut &[u8]) -> R<Self> {
        let ctl = take(data, 2)?;
        if ctl[0] == 0 {
            return Err((4, 0));
        }
        if ctl[1] > 1 {
            return Err((26, 0));
        }
        let spec: Value = serde_json::from_slice(SPEC).map_err(|_| (27, 0))?;
        if spec["base"][1] != deals::hash(super::SPEC) {
            return Err((31, 2));
        }
        Ok(Self {
            extra: ctl[0],
            action: ctl[1],
            plan: policy(&spec, CODE, 5, 3)?,
        })
    }

    pub(super) fn run(
        self,
        session: &mut Session<'_>,
        opening: &[u8],
        output: &mut impl Write,
    ) -> R<()> {
        let mut cursor = self.plan.kernel()?;
        let n = session.request.names.len() as u64;
        let mode = session.request.mode;
        let mut first = session.request.first;
        let saved = (self.action == 1)
            .then(|| Replies::index(opening, first))
            .transpose()?;
        let mut rows = count(opening);
        for _ in 0..self.extra {
            let &[next, remaining, reuse] =
                cursor.apply(&[first, rows, n, mode.into(), self.action.into()])?
            else {
                return Err((26, 0));
            };
            if next == 0 {
                return Err((26, remaining as usize));
            }
            let template = saved.as_ref().filter(|_| reuse == 1);
            let reply = session.step(self.action, next, mode, template)?;
            session.publish(output, &reply)?;
            rows = count(&reply);
            first = next;
        }
        Ok(())
    }
}

fn digits(mut first: u64, rows: u64) -> usize {
    let end = first + rows;
    let mut width = first.ilog10() + 1;
    let mut next = 10u64.pow(width);
    let mut total = 0;
    while first < end {
        let stop = next.min(end);
        total += (stop - first) as usize * width as usize;
        first = stop;
        width += 1;
        next *= 10;
    }
    total
}

pub(in super::super) fn batch(
    opening: Vec<u8>,
    mut first: u64,
    n: usize,
    mode: u8,
    extra: u8,
) -> R<Vec<u8>> {
    if extra == 0 {
        return Ok(opening);
    }
    let sequence = Sequence::decode(&mut [extra, 1].as_slice())?;
    let mut cursor = sequence.plan.kernel()?;
    let saved = Replies::index(&opening, first)?;
    let rows = saved.0.len() as u64;
    let fixed = opening.len() - digits(first, rows);
    let start = first;
    let mut total = opening.len();
    for _ in 0..extra {
        let &[next, remaining, reuse] = cursor.apply(&[first, rows, n as u64, mode.into(), 1])?
        else {
            return Err((26, 0));
        };
        if next == 0 || reuse != 1 {
            return Err((26, remaining as usize));
        }
        if next != first + rows {
            return Err((31, 2));
        }
        total += fixed + digits(next, rows);
        if total > 1 << 18 {
            return Err((4, 0));
        }
        first = next;
    }
    let mut result = Vec::with_capacity(total);
    result.extend_from_slice(&opening);
    for step in 1..=extra {
        saved.render(start + u64::from(step) * rows, &mut result)?;
    }
    if result.len() != total {
        return Err((27, 0));
    }
    Ok(result)
}

fn count(out: &[u8]) -> u64 {
    out.iter().filter(|&&b| b == b'\n').count() as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{json, respond};

    #[test]
    fn atomic_batch() {
        let row = |first, width, n| {
            let mut out = Vec::new();
            for i in 0..n {
                respond(
                    &mut out,
                    first + i,
                    &json!({"value":"a".repeat(width)}),
                    i as usize,
                )
                .unwrap();
            }
            out
        };
        for first in [1, 8, 98, 999, 9999, 999999999999999, (1u64 << 53) - 512] {
            let out = batch(row(first, 7, 3), first, 1, 2, 127).unwrap();
            assert_eq!(out, row(first, 7, 384));
            assert_eq!(out.capacity(), out.len());
        }
        let limit = 1u64 << 53;
        assert_eq!(
            batch(row(limit - 1, 2, 1), limit - 1, 1, 0, 1),
            Err((26, 0))
        );
        assert_eq!(
            batch(row(limit - 5, 2, 3), limit - 5, 1, 2, 1),
            Err((26, 2))
        );
        let room = (1 << 17) - row(1, 0, 1).len();
        assert_eq!(batch(row(1, room, 1), 1, 1, 0, 1).unwrap().len(), 1 << 18);
        assert_eq!(batch(row(9, room, 1), 9, 1, 0, 1), Err((4, 0)));
    }

    #[test]
    fn cursor() {
        let spec: Value = serde_json::from_slice(SPEC).unwrap();
        let plan = policy(&spec, CODE, 5, 3).unwrap();
        let mut kernel = plan.kernel().unwrap();
        let stop = 1u64 << 53;
        for first in [1, 9, 99, stop - 131, stop - 4, stop - 1] {
            for n in [1, 17, 128] {
                for rows in [1, n + 2, n + 3] {
                    for mode in 0..4 {
                        for action in 0..3 {
                            let id = first + rows;
                            let room = stop.saturating_sub(id);
                            let allowed =
                                action < 2 && mode < 3 && room >= if mode == 0 { 1 } else { n + 2 };
                            assert_eq!(
                                kernel.apply(&[first, rows, n, mode, action]).unwrap(),
                                [
                                    if allowed { id } else { 0 },
                                    room,
                                    u64::from(allowed && action == 1)
                                ]
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn reindex() {
        let response = |start| {
            let mut rep = Vec::new();
            for i in 0..130u64 {
                let value = json!({"id":i,"payload":"\n\"id\":9,\n\u{03b1}\r","rows":[1,2]});
                respond(&mut rep, start + i, &value, i as usize).unwrap();
            }
            rep
        };
        let before = response(9);
        let tails = Replies::index(&before, 9).unwrap();
        for id in [99, 999, (1u64 << 53) - 130] {
            let mut after = Vec::new();
            tails.render(id, &mut after).unwrap();
            assert_eq!(after, response(id));
        }
        assert!(Replies::index(&before, 1).is_err());
        assert!(Replies::index(&before[..before.len() - 1], 9).is_err());
        assert!(Replies::index(&[before.as_slice(), &response(139)].concat(), 9).is_err());
        let mut limit = Vec::new();
        respond(&mut limit, 1, &json!(""), 0).unwrap();
        let fill = (1 << 18) - limit.len();
        limit.clear();
        respond(&mut limit, 1, &json!("x".repeat(fill)), 0).unwrap();
        assert_eq!(limit.len(), 1 << 18);
        let mut buf = Vec::new();
        assert_eq!(
            Replies::index(&limit, 1).unwrap().render(10, &mut buf),
            Err((4, 0))
        );
    }
}
