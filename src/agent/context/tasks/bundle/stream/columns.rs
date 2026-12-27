use super::super::{Agent, reference};
use super::{BYTES, Batch, Capped, Value};
use crate::{R, grants, tranche};
use serde_json::json;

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

fn length(v: &Value) -> Option<usize> {
    let mut bytes = Vec::new();
    serde_json::to_writer(
        Capped {
            bytes: &mut bytes,
            limit: BYTES,
        },
        v,
    )
    .ok()?;
    Some(bytes.len())
}

fn rows(value: &Value) -> Option<&[Value]> {
    value
        .as_array()
        .filter(|rows| (1..=512).contains(&rows.len()))
        .map(Vec::as_slice)
}

fn execute(args: &[Value]) -> Option<Vec<u8>> {
    let [op, id, mask, constant, points, cap] = args else {
        return None;
    };
    if op != 106 {
        return None;
    }
    let code = u16::try_from(id.as_u64()?).ok()?;
    let kernel = Kernel::find(|n, _| n == code)?;
    let n = kernel.width;
    let bits = usize::try_from(mask.as_u64()?).ok()?;
    let fixed = constant.as_array()?;
    let data = rows(points)?;
    let cap = usize::try_from(cap.as_u64()?).ok()?;
    if n > FIELDS
        || bits >> n != 0
        || fixed.len() != bits.count_ones() as usize
        || !(9..=BYTES).contains(&cap)
    {
        return None;
    }
    plain(fixed)?;
    let extra = kernel.name.len() + 5 + length(constant)? - 2
        + usize::from(!fixed.is_empty() && fixed.len() != n);
    if (extra + 3) * data.len() + 1 > BYTES {
        return None;
    }
    let mut batch = Batch::new(cap);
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
    for point in data {
        let cells = point.as_array().filter(|v| v.len() == count)?;
        plain(cells)?;
        batch.push(point, extra, || {
            for (col, cell) in cells.iter().enumerate() {
                slots[varying[col]] = cell;
            }
            kernel.apply(&slots[..n])
        })?;
    }
    Some(batch.finish()?.0)
}

fn pack(source: &Value) -> Option<(usize, Value)> {
    let input = rows(source)?;
    let original = length(source)? + 5;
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
    let packed = serde_json::to_vec(&frame).ok()?.len();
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
    pub fn stream_columns(wire: &[u8]) -> Option<Vec<u8>> {
        if !wire.starts_with(b"[64,106,") || wire.len() > BYTES + 64 {
            return None;
        }
        let args: Vec<Value> = serde_json::from_slice(wire).ok()?;
        execute(&args[1..])
    }

    pub fn pack_columns(input: &Value, limit: usize) -> R<Value> {
        select(input, limit).ok_or((27, 2))
    }

    pub fn column_frame(input: &Value) -> R<Value> {
        pack(input).map(|(_, frame)| frame).ok_or((27, 2))
    }

    pub(crate) fn column_request(args: &[Value]) -> R<Value> {
        match args {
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
