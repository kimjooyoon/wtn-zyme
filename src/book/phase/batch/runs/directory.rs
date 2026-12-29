use super::super::{compact::patch, decode, sweep, validate};
use super::{R, REPEAT, Tape, Value};

#[derive(Default)]
struct Pending {
    first: i32,
    width: u16,
    step: i32,
    n: u16,
}

impl Pending {
    fn literal(&self, at: i32, out: &mut Vec<u8>) {
        out.extend((at as u16).to_le_bytes());
        out.extend((self.width - 1).to_le_bytes());
    }
    fn flush(&self, out: &mut Vec<u8>) {
        match self.n {
            0 => (),
            1 => self.literal(self.first, out),
            2 => {
                self.literal(self.first, out);
                self.literal(self.first + self.step, out);
            }
            _ => {
                out.extend((self.first as u16).to_le_bytes());
                out.extend(((self.width - 1) | REPEAT).to_le_bytes());
                out.extend((self.step as i16).to_le_bytes());
                out.extend(self.n.to_le_bytes());
            }
        }
    }
    fn push(&mut self, at: i32, width: u16, out: &mut Vec<u8>) {
        if self.width == width {
            if self.n == 1 {
                self.step = at - self.first;
                self.n = 2;
                return;
            }
            if at == self.first + self.step * i32::from(self.n) {
                self.n += 1;
                return;
            }
            if self.n == 2 {
                self.literal(self.first, out);
                self.first += self.step;
                self.step = at - self.first;
                return;
            }
        }
        self.flush(out);
        *self = Self {
            first: at,
            width,
            step: 0,
            n: 1,
        };
    }
}

struct Writer {
    pending: Pending,
    out: Vec<u8>,
    count: usize,
}

impl Writer {
    fn new(bytes: usize) -> Self {
        Self {
            pending: Pending::default(),
            out: Vec::with_capacity(bytes.max(8)),
            count: 0,
        }
    }
    fn push(&mut self, first: i32, width: u16, step: i32, n: u16) -> R<()> {
        if usize::from(n) > sweep::MAX_ROWS - self.count {
            return Err((4, self.count));
        }
        self.count += usize::from(n);
        for k in 0..n {
            self.pending
                .push(first + i32::from(k) * step, width, &mut self.out);
            if self.pending.n >= 2 && self.pending.step == step {
                self.pending.n += n - k - 1;
                break;
            }
        }
        Ok(())
    }
    fn insert(&mut self, rows: &[Value]) -> R<()> {
        for (i, row) in rows.iter().enumerate() {
            let (a, w, d, n) = decode(row, i, self.count)?;
            self.push(i32::from(a), w, d, n)?;
        }
        Ok(())
    }
    fn finish(mut self) -> R<Vec<u8>> {
        if self.count == 0 {
            return Err((4, 0));
        }
        self.pending.flush(&mut self.out);
        Ok(self.out)
    }
}

pub(in crate::book) fn compile(input: &Value) -> R<Vec<u8>> {
    if patch::typed(input) {
        return patch::open(input);
    }
    let rows = validate(input)?;
    let mut w = Writer::new(rows.len() * 4);
    w.insert(rows)?;
    w.finish()
}

pub(in crate::book::phase::batch) fn splice(tokens: Vec<u8>, edits: &Value) -> R<Vec<u8>> {
    let tape = Tape::program(&tokens)?;
    let edits = edits
        .as_array()
        .filter(|a| a.len() <= sweep::MAX_ROWS)
        .ok_or((27, 3))?;
    if edits.is_empty() {
        return Ok(tokens);
    }
    let mut spans = tape.spans().peekable();
    let mut writer = Writer::new(tokens.len());
    let mut take = |mut count: usize, mut out: Option<&mut Writer>| -> R<()> {
        while count > 0 {
            let (a, w, d, n) = spans.peek_mut().ok_or((31, 0))?;
            let k = usize::from(*n).min(count) as u16;
            if let Some(write) = out.as_mut() {
                write.push(*a, *w, *d, k)?
            }
            count -= usize::from(k);
            *n -= k;
            if *n == 0 {
                spans.next();
            } else {
                *a += i32::from(k) * *d;
            }
        }
        Ok(())
    };
    let mut cursor = 0;
    let mut previous = None;
    for (i, edit) in edits.iter().enumerate() {
        let [at, drop, add] = edit.as_array().ok_or((27, i))?.as_slice() else {
            return Err((27, i));
        };
        let index = |v: &Value| {
            v.as_u64()
                .filter(|&k| k <= tape.count as u64)
                .map(|k| k as usize)
                .ok_or((27, i))
        };
        let (at, drop) = (index(at)?, index(drop)?);
        let rows = add.as_array().ok_or((27, i))?;
        if at < cursor
            || previous == Some(at)
            || drop > tape.count - at
            || (drop == 0 && rows.is_empty())
            || rows.len() > sweep::MAX_ROWS
        {
            return Err((27, i));
        }
        take(at - cursor, Some(&mut writer))?;
        take(drop, None)?;
        writer.insert(rows)?;
        previous = Some(at);
        cursor = at + drop;
    }
    take(tape.count - cursor, Some(&mut writer))?;
    writer.finish()
}

#[cfg(test)]
mod tests {
    use super::super::super::{HEAD, expand};
    use super::super::{Tape, encode};
    use super::*;
    use serde_json::json;

    #[test]
    fn greedy_stream_matches_legacy_and_all_cross_token_boundaries() {
        let atlas = [
            json!([0, 1]),
            json!([1, 1]),
            json!([2, 1]),
            json!([2, 2]),
            json!([0, 1, 1, 5]),
            json!([2, 1, -1, 3]),
            json!([65535, 1, -65535, 2]),
            json!([0, 1, 0, 5]),
        ];
        for mut idx in 0..atlas.len().pow(5) {
            let mut raw = vec![0; HEAD];
            let rows = std::array::from_fn::<_, 5, _>(|i| {
                let r = &atlas[idx % atlas.len()];
                idx /= atlas.len();
                expand(&mut raw, r, i).unwrap();
                r
            });
            let body = compile(&json!(rows)).unwrap();
            assert!(encode(&raw[HEAD..]).eq(body.iter().copied()));
            let tape = Tape::program(&body).unwrap();
            let mut restored = Vec::new();
            tape.original(&[0; 32], |b| restored.extend_from_slice(b));
            assert_eq!(raw[HEAD..], restored[HEAD..]);
        }
    }
    #[test]
    fn exact_limits_and_bad_rows() {
        assert_eq!(
            compile(&json!([[32768, 32768, 0, 1024]])).unwrap(),
            [0, 128, 255, 255, 0, 0, 0, 4]
        );
        let dense = json!([[1, 1], [2, 2]].repeat(512));
        assert_eq!(compile(&dense).unwrap().len(), 4096);
        for r in [
            json!([]),
            json!([[0, 0]]),
            json!([[1, 1, 0, 1025]]),
            json!([[0, 1, -1, 3]]),
            json!([[0, 3, 2147483647, 1024]]),
            json!([[0, 1, 1, 1]]),
            json!([[65535, 2]]),
            json!([[0, 1, 0, 1024], [0, 1]]),
        ] {
            assert!(compile(&r).is_err());
        }
        assert!(Tape::program(&[]).is_err());
        assert!(Tape::program(&[0; 4100]).is_err());
        assert!(Tape::program(&[0, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0]).is_err());
    }
}
