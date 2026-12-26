use crate::wire::sha;
use serde_json::{Value, from_slice, json, to_vec};

pub type Counts = [usize; 3];
pub type Verdict = Result<Counts, (u8, usize)>;

pub struct Row {
    pub phase: u64,
    pub method: u64,
    pub session: bool,
    pub red: bool,
    pub calls: u64,
    pub bytes: u64,
    pub lookup: u64,
    pub offsets: [u64; 6],
    pub claim: Option<bool>,
}

impl Row {
    pub fn decode(v: &Value) -> Option<Self> {
        let [
            phase,
            method,
            session,
            red,
            calls,
            bytes,
            lookup,
            offsets,
            claim,
        ] = v.as_array()?.as_slice()
        else {
            return None;
        };
        let [a, b, c, d, e, f] = offsets.as_array()?.as_slice() else {
            return None;
        };
        Some(Self {
            phase: phase.as_u64()?,
            method: method.as_u64()?,
            session: session.as_bool()?,
            red: red.as_bool()?,
            calls: calls.as_u64()?,
            bytes: bytes.as_u64()?,
            lookup: lookup.as_u64()?,
            offsets: [
                a.as_u64()?,
                b.as_u64()?,
                c.as_u64()?,
                d.as_u64()?,
                e.as_u64()?,
                f.as_u64()?,
            ],
            claim: claim.as_bool(),
        })
    }

    fn bin(&self) -> Result<usize, u8> {
        let [delivery, green, start, stop, next, accepted] = self.offsets;
        if self.phase > 3
            || self.method > 4
            || delivery > green
            || start >= stop
            || stop > next
            || next > accepted
        {
            return Err(27);
        }
        let bin = match stop.cmp(&green) {
            std::cmp::Ordering::Less => 0,
            std::cmp::Ordering::Equal => 1,
            std::cmp::Ordering::Greater if start >= green => 2,
            _ => return Err(27),
        };
        match (bin, self.phase, self.claim) {
            (0 | 1, 0..=2, Some(false)) | (2, 3, Some(true)) => Ok(bin),
            _ => Err(31),
        }
    }
}

fn run(start: usize, mut bins: Counts, rows: &[Value]) -> Verdict {
    for (i, v) in rows.iter().enumerate() {
        let k = Row::decode(v)
            .ok_or(27)
            .and_then(|r| r.bin())
            .map_err(|code| (code, start + i))?;
        bins[k] += 1;
    }
    Ok(bins)
}

pub fn frame(rev: &Value, body: &Value) -> Verdict {
    let rows = body.as_array().ok_or((27, 2))?;
    if !(1..=4096).contains(&rows.len())
        || !rev.as_str().is_some_and(|s| {
            s.len() == 40 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        })
    {
        return Err((27, 1));
    }
    run(0, [0; 3], rows)
}

pub fn packet(rev: &Value, body: &Value, result: Verdict) -> Value {
    match result {
        Ok(bins) => json!([
            60,
            [
                189,
                "synthetic",
                rev,
                sha(&to_vec(body).unwrap()),
                bins.iter().sum::<usize>(),
                bins,
                "unattributed"
            ]
        ]),
        Err((code, pos)) => json!([-1, code, pos]),
    }
}

pub struct Saved<'a> {
    revision: &'a str,
    rows: &'a [Vec<u8>],
    bins: Counts,
}

fn decode(records: &[Vec<u8>]) -> Option<Vec<Value>> {
    records.iter().map(|row| from_slice(row).ok()).collect()
}

impl<'a> Saved<'a> {
    pub fn bind(revision: &'a str, rows: &'a [Vec<u8>], receipt: &Value) -> Option<Self> {
        if !(1..=4096).contains(&rows.len()) {
            return None;
        }
        let body = Value::Array(decode(rows)?);
        let rev = Value::from(revision);
        let bins = frame(&rev, &body).ok()?;
        (packet(&rev, &body, Ok(bins)) == *receipt).then_some(Self {
            revision,
            rows,
            bins,
        })
    }

    pub fn resume(&self, revision: &str, rows: &[Vec<u8>]) -> Option<Verdict> {
        if self.revision != revision {
            return None;
        }
        let tail = rows.strip_prefix(self.rows)?;
        if rows.len() > 4096 {
            return Some(Err((27, 1)));
        }
        Some(run(self.rows.len(), self.bins, &decode(tail)?))
    }
}
