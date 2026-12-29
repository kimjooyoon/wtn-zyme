use super::super::{Agent, reference};
use super::{BYTES, Batch, Value};
use crate::{R, grants, tranche};
use serde::{
    Deserializer,
    de::{DeserializeSeed, Error, SeqAccess, Visitor},
};
use serde_json::json;
use std::{fmt, io};

mod checked;
mod indexed;
const FIELDS: usize = 16;

struct Kernel {
    code: u16,
    name: &'static str,
    width: usize,
    target: Option<(&'static tranche::Family, &'static tranche::Step)>,
}

impl Kernel {
    fn find(is: impl Fn(u16, &str) -> bool) -> Option<Self> {
        if let Some(s) = grants::STEPS.iter().find(|s| is(s.id, s.name)) {
            return Some(Self {
                code: s.id,
                name: s.name,
                width: s.n,
                target: None,
            });
        }
        for f in tranche::FAMILIES {
            if let Some(s) = f.steps.iter().find(|s| is(s.id, s.name)) {
                return Some(Self {
                    code: s.id,
                    name: s.name,
                    width: s.fields.len(),
                    target: Some((f, s)),
                });
            }
        }
        None
    }
    fn preview(&self, args: &[&Value]) -> Option<Value> {
        match self.target {
            Some((f, s)) => f.preview(s, args).ok(),
            None => grants::preview(grants::STEPS.iter().find(|s| s.id == self.code)?, args),
        }
    }
    fn apply(&self, args: &[&Value]) -> Option<Value> {
        let row = match self.target {
            Some((f, s)) => f.eval(s, args),
            None => grants::run(grants::STEPS.iter().find(|s| s.id == self.code)?, args),
        }
        .ok()?;
        Some(Value::Array(vec![row]))
    }
}

fn plain(row: &[Value]) -> Option<()> {
    for v in row {
        if reference(v, "2").ok()?.is_some() {
            return None;
        }
    }
    Some(())
}

struct Capacity(usize);

impl io::Write for Capacity {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0 = self
            .0
            .checked_sub(buf.len())
            .ok_or(io::ErrorKind::WriteZero)?;
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn length<T: serde::Serialize + ?Sized>(v: &T, limit: usize) -> Option<usize> {
    let mut remaining = Capacity(limit);
    serde_json::to_writer(&mut remaining, v).ok()?;
    Some(limit - remaining.0)
}

fn rows(value: &Value) -> Option<&[Value]> {
    value
        .as_array()
        .filter(|rows| (1..=512).contains(&rows.len()))
        .map(Vec::as_slice)
}

struct Fold<'a> {
    kernel: Kernel,
    slots: [&'a Value; FIELDS],
    varying: [usize; FIELDS],
    count: usize,
    extra: usize,
    batch: Batch,
}

impl<'a> Fold<'a> {
    fn new(code: u16, bits: usize, constant: &'a Value, cap: usize) -> Option<Self> {
        let kernel = Kernel::find(|n, _| n == code)?;
        let n = kernel.width;
        let fixed = constant.as_array()?;
        if n > FIELDS
            || bits >> n != 0
            || fixed.len() != bits.count_ones() as usize
            || !(9..=BYTES).contains(&cap)
        {
            return None;
        }
        plain(fixed)?;
        let extra = kernel.name.len() + 5 + length(constant, BYTES)? - 2
            + usize::from(!fixed.is_empty() && fixed.len() != n);
        let mut slots = [&Value::Null; FIELDS];
        let mut varying = [0; FIELDS];
        let mut next = fixed.iter();
        let mut count = 0;
        for (i, slot) in slots[..n].iter_mut().enumerate() {
            if bits & (1 << i) != 0 {
                *slot = next.next()?
            } else {
                varying[count] = i;
                count += 1;
            }
        }
        Some(Self {
            kernel,
            slots,
            varying,
            count,
            extra,
            batch: Batch::new(cap),
        })
    }

    fn push(&mut self, point: &Value) -> Option<()> {
        let cells = point.as_array().filter(|v| v.len() == self.count)?;
        plain(cells)?;
        self.batch.push(point, self.extra, || {
            let mut slots = self.slots;
            for (col, cell) in cells.iter().enumerate() {
                slots[self.varying[col]] = cell;
            }
            self.kernel.apply(&slots[..self.kernel.width])
        })
    }
}

fn execute(args: &[Value]) -> Option<Vec<u8>> {
    let [op, id, mask, fixed, points, cap] = args else {
        return None;
    };
    if op != 106 {
        return None;
    }
    let mut fold = Fold::new(
        id.as_u64()?.try_into().ok()?,
        mask.as_u64()?.try_into().ok()?,
        fixed,
        cap.as_u64()?.try_into().ok()?,
    )?;
    let data = rows(points)?;
    if (fold.extra + 3) * data.len() + 1 > BYTES {
        return None;
    }
    for point in data {
        fold.push(point)?;
    }
    Some(fold.batch.finish()?.0)
}

impl<'de> DeserializeSeed<'de> for Fold<'_> {
    type Value = Vec<u8>;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
        d.deserialize_seq(self)
    }
}
impl<'de> Visitor<'de> for Fold<'_> {
    type Value = Vec<u8>;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("points")
    }
    fn visit_seq<A: SeqAccess<'de>>(mut self, mut seq: A) -> Result<Vec<u8>, A::Error> {
        while let Some(row) = seq.next_element::<Value>()? {
            self.push(&row).ok_or_else(|| A::Error::custom("column"))?;
        }
        Ok(self
            .batch
            .finish()
            .ok_or_else(|| A::Error::custom("size"))?
            .0)
    }
}

struct Frame(usize);

impl<'de> Visitor<'de> for Frame {
    type Value = Vec<u8>;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("106")
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<u8>, A::Error> {
        let fault = || A::Error::custom("frame");
        if seq.next_element::<u8>()? != Some(64) || seq.next_element::<u8>()? != Some(106) {
            return Err(fault());
        }
        let code = seq.next_element::<u16>()?.ok_or_else(fault)?;
        let mask = seq.next_element::<usize>()?.ok_or_else(fault)?;
        let fixed = seq.next_element::<Value>()?.ok_or_else(fault)?;
        let fold = Fold::new(code, mask, &fixed, self.0).ok_or_else(fault)?;
        let bytes = seq.next_element_seed(fold)?.ok_or_else(fault)?;
        if seq.next_element::<usize>()? != Some(self.0)
            || seq.next_element::<serde::de::IgnoredAny>()?.is_some()
        {
            return Err(fault());
        }
        Ok(bytes)
    }
}

fn pack(source: &Value) -> Option<(usize, Value)> {
    let input = rows(source)?;
    let original = length(source, BYTES)? + 5;
    let [op, first] = input[0].as_array()?.as_slice() else {
        return None;
    };
    let name = op.as_str()?;
    let kernel = Kernel::find(|_, s| s == name)?;
    let first = first
        .as_array()
        .filter(|r| r.len() == kernel.width && r.len() <= FIELDS)?;
    let mut bits = (1usize << first.len()) - 1;
    let mut columns = Vec::with_capacity(input.len());
    for row in input {
        let [key, values] = row.as_array()?.as_slice() else {
            return None;
        };
        if key != op {
            return None;
        }
        let args = values.as_array().filter(|v| v.len() == first.len())?;
        plain(args)?;
        for (i, cell) in args.iter().enumerate() {
            if bits & (1 << i) != 0
                && (*cell != first[i]
                    || serde_json::to_vec(cell).ok()? != serde_json::to_vec(&first[i]).ok()?)
            {
                bits &= !(1 << i);
            }
        }
        columns.push(args)
    }
    let select = |args: &[Value], fixed: bool| {
        Value::Array(
            args.iter()
                .enumerate()
                .filter(|(i, _)| (bits & (1 << i) != 0) == fixed)
                .map(|(_, x)| x.clone())
                .collect(),
        )
    };
    let constants = select(first, true);
    let variables = columns.into_iter().map(|r| select(r, false)).collect();
    let frame = Value::Array(vec![
        64.into(),
        106.into(),
        kernel.code.into(),
        bits.into(),
        constants,
        Value::Array(variables),
        BYTES.into(),
    ]);
    Some((original, frame))
}

fn select(source: &Value, limit: usize) -> Option<Value> {
    let (original, frame) = pack(source)?;
    let packed = length(&frame, BYTES + 64)?;
    let spec = json!([
        frame[2],
        frame[3],
        frame[5].as_array()?.len(),
        original,
        packed
    ]);
    let pick = if limit < original.min(packed) {
        Value::Null
    } else if packed < original {
        frame
    } else {
        json!([71, source])
    };
    Some(Value::Array(vec![
        64.into(),
        107.into(),
        spec,
        pick,
        false.into(),
    ]))
}

impl Agent {
    pub(crate) fn preview_reply(program: &Value) -> Option<Vec<u8>> {
        let grouped = match program.as_array()?.as_slice() {
            [op, _] if op == 71 => false,
            [op, kind, ..] if op == 64 && matches!(kind.as_u64(), Some(106 | 109 | 118)) => true,
            _ => return None,
        };
        let mut wire = Vec::with_capacity(length(program, BYTES + 64)?);
        serde_json::to_writer(&mut wire, program).ok()?;
        if grouped {
            Self::stream_columns(&wire)
        } else {
            Self::stream_bundle(&wire)
        }
    }

    pub fn stream_columns(wire: &[u8]) -> Option<Vec<u8>> {
        if wire.starts_with(b"[64,109,") || wire.starts_with(b"[64,118,") {
            return indexed::stream(wire);
        }
        if !wire.starts_with(b"[64,106,") || wire.len() > BYTES + 64 {
            return None;
        }
        let body = wire.trim_ascii_end().strip_suffix(b"]")?;
        let last = body.iter().rposition(|&b| b == b',')?;
        let cap = serde_json::from_slice::<usize>(&body[last + 1..]).ok()?;
        let mut d = serde_json::Deserializer::from_slice(wire);
        let bytes = d.deserialize_seq(Frame(cap)).ok()?;
        d.end().ok()?;
        Some(bytes)
    }

    pub fn pack_columns(input: &Value, limit: usize) -> R<Value> {
        select(input, limit).ok_or((27, 2))
    }

    pub fn column_frame(input: &Value) -> R<Value> {
        pack(input).map(|(_, frame)| frame).ok_or((27, 2))
    }

    pub(crate) fn column_request(args: &[Value]) -> R<Value> {
        match args {
            [op, rows, input, output] if op == 116 => checked::request(rows, input, output),
            [op, pin, names, payouts, claims, cap] if op == 111 => {
                let no = (27, 2);
                let cap = cap
                    .as_u64()
                    .filter(|n| (1..=BYTES as u64).contains(n))
                    .ok_or(no)?;
                length(args, BYTES - 3).ok_or(no)?;
                let result = crate::octets::payouts::join(pin, names, payouts, claims).ok_or(no)?;
                length(&result, cap as usize).ok_or(no)?;
                Ok(result)
            }
            [op, ..] if op == 109 || op == 110 || op == 118 || op == 119 => indexed::request(args),
            [op, rows, cap] if op == 107 => Self::pack_columns(
                rows,
                usize::try_from(cap.as_u64().ok_or((27, 3))?).map_err(|_| (27, 3))?,
            ),
            [op, ..] if op == 106 => {
                serde_json::from_slice(&execute(args).ok_or((27, 2))?).map_err(|_| (27, 2))
            }
            _ => Err((27, 1)),
        }
    }
}
