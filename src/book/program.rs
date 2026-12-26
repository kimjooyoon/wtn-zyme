use super::{MAX_EVENTS, R, Value, held, json, post, series::Series};

pub const MAX_FRAME: usize = 65536;
type Query = (u16, Option<u16>);

pub struct Program {
    rows: String,
    pattern: Vec<Query>,
    sizes: [u64; 5],
    digest: [u8; 32],
}

impl Program {
    pub fn open(pin: &[u8; 32], tag: &[u8; 32], frame: &[u8]) -> R<Self> {
        if frame.len() > MAX_FRAME {
            return Err((4, 0));
        }
        let pair: [Value; 2] = serde_json::from_slice(frame).map_err(|_| (13, 0))?;
        if serde_json::to_vec(&pair).map_err(|_| (13, 0))? != frame {
            return Err((27, 0));
        }
        let program = Self::build(pin, frame, &pair[0], &pair[1], true)?;
        if &program.digest != tag {
            return Err((31, 0));
        }
        Ok(program)
    }

    pub fn pattern(&self) -> &[Query] {
        &self.pattern
    }

    pub fn into_parts(self) -> (String, impl ExactSizeIterator<Item = Query>) {
        let pattern = self.pattern;
        let ids = (0..self.sizes[2] as usize).map(move |i| pattern[i % pattern.len()]);
        (self.rows, ids)
    }

    fn build(pin: &[u8; 32], frame: &[u8], events: &Value, queries: &Value, keep: bool) -> R<Self> {
        let writes = Series::parse(events.as_array().ok_or((27, 3))?)?.ok_or((27, 3))?;
        let Some([kind, total, cycle]) = queries.as_array().map(Vec::as_slice) else {
            return Err((27, 4));
        };
        if kind != 2 {
            return Err((27, 4));
        }
        let count = total
            .as_u64()
            .filter(|n| (1..=MAX_EVENTS as u64).contains(n))
            .ok_or((4, 4))? as usize;
        let cycle = cycle
            .as_array()
            .filter(|v| (1..=count).contains(&v.len()))
            .ok_or((4, 4))?;
        let mut h = post::Binding::new(78, pin, &(frame.len() as u32).to_le_bytes());
        h.extend(frame);
        let mut rows = String::with_capacity(if keep { 16 * writes.count } else { 4096 });
        let mut debit = 0;
        let mut cut = 0;
        writes.emit(|i, event| {
            post::statement(&mut rows, event).ok_or((27, i))?;
            rows.push('\n');
            debit += event[3];
            if !keep && rows.len() >= 4032 {
                h.extend(rows.as_bytes());
                cut += rows.len();
                rows.clear();
            }
            Ok(())
        })?;
        h.extend(rows.as_bytes());
        cut += rows.len();
        let mut pattern = Vec::with_capacity(cycle.len());
        let mut block = String::with_capacity(14 * cycle.len());
        let mut tail = 0;
        for (i, row) in cycle.iter().enumerate() {
            let q = held::query(row, i)?;
            post::question(&mut block, q).map_err(|_| (11, i))?;
            pattern.push(q);
            if i + 1 == count % cycle.len() {
                tail = block.len();
            }
        }
        let copies = count / cycle.len();
        for _ in 0..copies {
            h.extend(block.as_bytes());
        }
        h.extend(&block.as_bytes()[..tail]);
        let bytes = cut + copies * block.len() + tail;
        Ok(Self {
            rows,
            pattern,
            digest: h.finish(),
            sizes: [
                writes.count as u64,
                debit,
                count as u64,
                cut as u64,
                bytes as u64,
            ],
        })
    }
}

pub(super) fn lower(rev: &Value, pin: &[u8; 32], events: &Value, queries: &Value) -> R<Value> {
    let frame = serde_json::to_string(&[events, queries]).map_err(|_| (13, 0))?;
    if frame.len() > MAX_FRAME {
        return Err((4, 0));
    }
    let p = Program::build(pin, frame.as_bytes(), events, queries, false)?;
    Ok(Value::Array(vec![
        json!(64),
        json!([78, 3, rev, hex::encode(p.digest)]),
        json!(p.sizes),
        Value::String(frame),
    ]))
}
