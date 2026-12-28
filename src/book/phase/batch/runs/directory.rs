use super::super::{decode, validate};
use super::{R, REPEAT, Value};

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

pub(in crate::book) fn compile(input: &Value) -> R<Vec<u8>> {
    let rows = validate(input)?;
    let mut pending = Pending::default();
    let mut out = Vec::with_capacity((rows.len() * 4).max(8));
    let mut used = 0;
    for (i, row) in rows.iter().enumerate() {
        let (first, width, step, n) = decode(row, i, used)?;
        used += usize::from(n);
        for k in 0..n {
            pending.push(i32::from(first) + i32::from(k) * step, width, &mut out);
            if pending.n >= 2 && pending.step == step {
                pending.n += n - k - 1;
                break;
            }
        }
    }
    pending.flush(&mut out);
    Ok(out)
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
