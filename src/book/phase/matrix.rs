use super::{LIMIT, PhaseBook, R, Value, json, post, sweep};
mod evaluate;
mod schedule;
#[cfg(test)]
mod tests;

pub const OP: u8 = 135;
const WIDTH: usize = 6;
const HEADER: usize = 38;
const BASE: usize = 8;
const HEAD: usize = HEADER + BASE;
const MAX: usize = 256;
pub const MAX_FRAME: usize = HEAD + WIDTH * MAX;
pub(in crate::book) const MAX_DIR: usize = MAX_FRAME - HEADER;

pub struct Matrix<'a> {
    revision: [u8; 32],
    limit: usize,
    base: Seq,
    repeat: usize,
    rows: &'a [[u8; WIDTH]],
    logical: usize,
}

#[derive(Clone, Copy)]
struct Seq {
    start: usize,
    step: usize,
    n: usize,
}

impl Seq {
    fn last(self) -> usize {
        self.start + (self.n - 1) * self.step
    }
    fn project(self, w: Self) -> Self {
        Self {
            start: self.start + w.start * self.step,
            step: self.step * w.step,
            n: w.n,
        }
    }
    fn words(self) -> usize {
        self.n.min(self.last() / 64 - self.start / 64 + 1)
    }
}

fn fields<const N: usize>(raw: &[u8]) -> [usize; N] {
    let words = raw.as_chunks::<2>().0;
    std::array::from_fn(|i| usize::from(u16::from_le_bytes(words[i])))
}
fn window(row: &[u8; WIDTH]) -> Seq {
    let [start, n, step] = fields(row);
    Seq { start, n, step }
}

pub fn seal(frame: &[u8]) -> [u8; 32] {
    post::seal(OP, &[0; 32], frame)
}

impl<'a> Matrix<'a> {
    pub fn open(frame: &'a [u8], tag: &[u8; 32]) -> R<Self> {
        if !(HEAD + WIDTH..=MAX_FRAME).contains(&frame.len()) || frame[..2] != [OP, 1] {
            return Err((27, 0));
        }
        if &seal(frame) != tag {
            return Err((31, 0));
        }
        let revision = frame[2..34].try_into().map_err(|_| (27, 0))?;
        let limit = u32::from_le_bytes(frame[34..38].try_into().map_err(|_| (27, 0))?) as usize;
        Self::parse(&frame[HEADER..], revision, limit)
    }

    fn parse(dir: &'a [u8], revision: [u8; 32], limit: usize) -> R<Self> {
        if !(BASE + WIDTH..=MAX_DIR).contains(&dir.len()) {
            return Err((27, 0));
        }
        let [start, step, n, repeat] = fields(&dir[..BASE]);
        let base = Seq { start, step, n };
        let (rows, tail) = dir[BASE..].as_chunks::<WIDTH>();
        if !tail.is_empty()
            || !(1..=sweep::MAX_REPLY).contains(&limit)
            || step == 0
            || n == 0
            || repeat == 0
            || n * repeat > LIMIT
            || base.last() > usize::from(u16::MAX)
        {
            return Err((27, 0));
        }
        let mut logical = n;
        for (i, row) in rows.iter().enumerate() {
            let w = window(row);
            if w.n == 0 || !(1..=LIMIT).contains(&w.step) || w.last() >= n {
                return Err((27, i));
            }
            logical += w.n;
        }
        Ok(Self {
            revision,
            limit,
            base,
            repeat,
            rows,
            logical: logical * repeat,
        })
    }

    pub(in crate::book) fn embedded(dir: &'a [u8], rev: [u8; 32]) -> R<Self> {
        let n = dir.len().saturating_sub(BASE) / WIDTH;
        Self::parse(dir, rev, n * super::batch::ROW_BYTES)
    }

    pub(in crate::book) fn base_len(&self) -> usize {
        self.base.n
    }

    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    pub(in crate::book) fn poststate(
        &self,
        rev: [u8; 32],
        day: u64,
        lookup: impl FnMut(u16) -> Option<&'static str>,
    ) -> R<Vec<u8>> {
        let view = Self {
            revision: rev,
            ..*self
        };
        let mut bytes = view.snapshot(day, lookup)?;
        if bytes.len() >= self.limit {
            return Err((4, 0));
        }
        bytes.push(b'\n');
        Ok(bytes)
    }

    pub fn revision(&self) -> [u8; 32] {
        self.revision
    }
    pub fn bounds(&self) -> [u16; 2] {
        [self.base.start as u16, self.base.last() as u16]
    }
    pub fn limit(&self) -> usize {
        self.limit
    }
    pub fn positions(&self) -> usize {
        self.logical
    }
}

fn emit(frame: &mut Vec<u8>, start: u16, n: u16, step: u16) {
    for word in [start, n, step] {
        frame.extend(word.to_le_bytes())
    }
}

fn encode(rows: &Value, compact: bool, frame: &mut Vec<u8>) -> R<()> {
    let rows = rows
        .as_array()
        .filter(|r| (1..=MAX).contains(&r.len()))
        .ok_or((4, 4))?;
    for (i, row) in rows.iter().enumerate() {
        let parse = |v: &Value| {
            v.as_u64()
                .and_then(|x| u16::try_from(x).ok())
                .ok_or((27, i))
        };
        match row.as_array().ok_or((27, i))?.as_slice() {
            [a, n] => emit(frame, parse(a)?, parse(n)?, 1),
            [a, n, d] => emit(frame, parse(a)?, parse(n)?, parse(d)?),
            [a, n, d, j, k] if compact => {
                let (a, n, d, k) = (parse(a)?, parse(n)?, parse(d)?, parse(k)?);
                let j = j
                    .as_i64()
                    .and_then(|x| i32::try_from(x).ok())
                    .ok_or((27, i))?;
                if k < 2 || usize::from(k) > MAX {
                    return Err((27, i));
                }
                for r in 0..k {
                    let offset = i64::from(a) + i64::from(r) * i64::from(j);
                    emit(frame, u16::try_from(offset).map_err(|_| (27, i))?, n, d)
                }
            }
            _ => return Err((27, i)),
        }
        if frame.len() > MAX_FRAME {
            return Err((4, i));
        }
    }
    Ok(())
}

fn named<'a>(v: &'a Value, pin: &Value) -> R<([u16; 4], &'a Value)> {
    let ids = &v["ids"];
    if !v.as_object().is_some_and(|m| {
        m.keys().all(|k| {
            matches!(
                k.as_str(),
                "ids" | "windows" | "repeat" | "counts_only" | "revision"
            )
        })
    }) || !ids.as_object().is_some_and(|m| {
        m.keys()
            .all(|k| matches!(k.as_str(), "prefix" | "first" | "step" | "count" | "grow"))
    }) || v.get("counts_only").is_some_and(|x| x != true)
        || v.get("revision").is_some_and(|p| p != pin)
        || ids["prefix"] != "c"
    {
        return Err((27, 3));
    }
    let first = ids["first"]
        .as_str()
        .filter(|s| s.len() <= 5)
        .ok_or((27, 3))?;
    let start = first
        .parse::<u16>()
        .ok()
        .filter(|n| n.to_string() == first)
        .ok_or((27, 3))?;
    let number = |v: &Value| {
        v.as_u64()
            .and_then(|x| u16::try_from(x).ok())
            .ok_or((27, 3))
    };
    let step = ids.get("step").map_or(Ok(1), number)?;
    let n = number(&ids["count"])?;
    let grow = ids
        .get("grow")
        .map_or(Some(false), Value::as_bool)
        .ok_or((27, 3))?;
    if !grow
        && u64::from(start) + u64::from(step) * u64::from(n.saturating_sub(1))
            >= 10u64.pow(first.len() as u32)
    {
        return Err((27, 3));
    }
    Ok((
        [start, step, n, v.get("repeat").map_or(Ok(1), number)?],
        &v["windows"],
    ))
}

fn base_fields(dims: &Value) -> R<[u16; 4]> {
    <[u16; 4] as serde::Deserialize>::deserialize(dims).map_err(|_| (27, 3))
}

pub(in crate::book) fn directory(pin: &[u8; 32], input: &Value) -> R<Vec<u8>> {
    let (dims, rows, compact) = match input.as_array().map(Vec::as_slice) {
        Some([dims, rows]) => (base_fields(dims)?, rows, true),
        Some([family, op, shape, len, tag, raw, flag])
            if family == 64 && op == OP && flag == false =>
        {
            let hex = raw
                .as_str()
                .filter(|s| s.len() <= 2 * MAX_FRAME)
                .ok_or((27, 6))?;
            let frame = hex::decode(hex).map_err(|_| (27, 6))?;
            let m = Matrix::open(&frame, &post::revision(tag)?)?;
            if &m.revision() != pin
                || len != frame.len()
                || *shape != json!([m.row_count(), m.bounds(), m.prices(), m.limit()])
                || m.limit() < m.row_count() * super::batch::ROW_BYTES
                || hex != hex::encode(&frame)
            {
                return Err((31, 6));
            }
            return Ok(frame[HEADER..].to_vec());
        }
        None if input.is_object() && input.get("revision").is_none() => {
            let (dims, rows) = named(input, &Value::Null)?;
            (dims, rows, false)
        }
        _ => return Err((27, 6)),
    };
    let mut bytes =
        Vec::with_capacity(BASE + WIDTH * rows.as_array().map_or(0, |r| r.len().min(MAX)));
    for item in dims {
        bytes.extend(item.to_le_bytes())
    }
    encode(rows, compact, &mut bytes)?;
    Matrix::embedded(&bytes, *pin)?;
    Ok(bytes)
}

pub(in crate::book) fn compile(args: &[Value]) -> R<Value> {
    let (pin, dims, rows, reply, cap, compact) = match args {
        [_, pin, dims, rows, reply, cap] => {
            let dims = base_fields(dims)?;
            (pin, dims, rows, reply, cap, true)
        }
        [_, pin, v, reply, cap] => {
            let (dims, rows) = named(v, pin)?;
            (pin, dims, rows, reply, cap, false)
        }
        _ => return Err((27, 1)),
    };
    let cap = cap.as_u64().ok_or((27, 6))?;
    let limit = reply
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .ok_or((27, 5))?;
    let mut frame =
        Vec::with_capacity(HEAD + WIDTH * rows.as_array().map_or(0, |r| r.len().min(MAX)));
    frame.extend([OP, 1]);
    frame.extend(post::revision(pin)?);
    frame.extend(limit.to_le_bytes());
    for item in dims {
        frame.extend(item.to_le_bytes())
    }
    encode(rows, compact, &mut frame)?;
    let tag = seal(&frame);
    let m = Matrix::open(&frame, &tag)?;
    let shape = json!([m.rows.len(), m.bounds(), m.prices(), m.limit]);
    let raw = (cap >= 2 * frame.len() as u64).then(|| hex::encode(&frame));
    Ok(json!([
        64,
        OP,
        shape,
        frame.len(),
        hex::encode(tag),
        raw,
        false
    ]))
}

pub(crate) fn templates() -> impl Iterator<Item = Value> {
    [
        json!(["phase_matrix",["revision","base","windows","reply_B","max_hex_B"],
            [1,5,[[64,OP,{"1":[0]},{"1":[1]},{"1":[2]},{"1":[3]},{"1":[4]}]],[{"0":[0]}]]]),
        json!(["phase_matrix_mcp",["revision","phases_args","reply_B","max_hex_B"],
            [1,4,[[64,OP,{"1":[0]},{"1":[1]},{"1":[2]},{"1":[3]}]],[{"0":[0]}]]]),
    ]
    .into_iter()
    .chain(crate::book::fused::matrix::templates())
}
