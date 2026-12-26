use serde_json::{Value, json};
use wtn_zyme::Fault;

type Result<T> = std::result::Result<T, Fault>;
type Block = ([u8; 32], Value, Value);
const TOP: usize = 65536;
const GRAPH: usize = 4096;
const HEAD: [u8; 4] = [0x93, 3, 2, 0xc6];
const BAD: Fault = (27, 0);

pub struct Encoder(Vec<u8>);

impl Encoder {
    pub fn new() -> Self {
        Self(vec![0; 12])
    }

    pub fn group(&mut self, emit: impl FnOnce(&mut Self) -> Result<usize>) -> Result<usize> {
        let offset = self.0.len();
        let count = emit(self)?;
        let end = self.0.len();
        self.number(count as u64);
        let width = self.0.len() - end;
        self.0[offset..].rotate_right(width);
        Ok(count)
    }

    pub fn number(&mut self, mut n: u64) {
        while n >= 128 {
            self.0.push(n as u8 | 128);
            n >>= 7;
        }
        self.0.push(n as u8);
    }

    pub fn bytes(&mut self, data: &[u8]) {
        self.number(data.len() as u64);
        self.0.extend(data)
    }

    fn values(&mut self, data: &Value) -> Result<()> {
        let fields = data.as_array().ok_or(BAD)?;
        self.number(fields.len() as u64);
        for item in fields {
            self.0.push(byte(item)?);
        }
        Ok(())
    }

    fn reference(&mut self, i: usize, node: &Value) -> Result<()> {
        let n = node.as_u64().ok_or((23, i))?;
        self.number(
            (i as u64)
                .checked_sub(n)
                .and_then(|k| k.checked_sub(1))
                .ok_or((23, i))?,
        );
        Ok(())
    }

    pub fn block(&mut self, (pin, program, args): Block) -> Result<()> {
        let [v, body] = program.as_array().ok_or(BAD)?.as_slice() else {
            return Err(BAD);
        };
        let nodes = body.as_array().ok_or(BAD)?;
        let mut params = args.as_array().ok_or(BAD)?.iter();
        if v != 1 || !(1..=GRAPH).contains(&nodes.len()) {
            return Err((4, nodes.len()));
        }
        self.0.extend(pin);
        self.number(nodes.len() as u64);
        for (i, node) in nodes.iter().enumerate() {
            let a = node.as_array().ok_or((27, i))?;
            let tag = byte(a.first().ok_or((27, i))?)?;
            match (tag, a.as_slice()) {
                (0, [_, ty, _]) | (1, [_, ty]) => {
                    let ty = byte(ty)?;
                    if ty > 3 {
                        return Err((26, i));
                    }
                    let x = if tag == 1 {
                        params.next().ok_or((25, i))?
                    } else {
                        &a[2]
                    };
                    self.0.push(tag * 4 + ty);
                    if ty == 0 {
                        self.number(x.as_u64().ok_or((27, i))?)
                    } else {
                        self.values(x)?
                    }
                }
                (2 | 3, [_, r]) => {
                    self.0.push(tag + 6);
                    self.reference(i, r)?;
                }
                (4 | 5, [_, key, refs]) => {
                    let refs = refs.as_array().ok_or((27, i))?;
                    if tag == 5 {
                        let id = byte(key)?;
                        if adjacent(id, refs, i) {
                            self.0.push(12 + id * 8 + refs.len() as u8);
                            continue;
                        }
                        self.0.extend([11, id]);
                    } else {
                        self.0.push(10);
                        self.values(key)?;
                    }
                    self.number(refs.len() as u64);
                    for r in refs {
                        self.reference(i, r)?
                    }
                }
                _ => return Err((27, i)),
            }
        }
        if params.next().is_some() {
            return Err((25, nodes.len()));
        }
        Ok(())
    }

    pub fn finish(mut self) -> Result<Vec<u8>> {
        let n = self.0.len();
        if n >= 1 << 24 {
            return Err((4, n));
        }
        self.0[..4].copy_from_slice(&((n - 4) as u32).to_le_bytes());
        self.0[4..8].copy_from_slice(&HEAD);
        self.0[8..12].copy_from_slice(&((n - 12) as u32).to_be_bytes());
        Ok(self.0)
    }
}

fn byte(y: &Value) -> Result<u8> {
    y.as_u64().and_then(|n| u8::try_from(n).ok()).ok_or(BAD)
}

fn adjacent(id: u8, refs: &[Value], i: usize) -> bool {
    id < 19
        && refs.len() <= 7
        && refs.len() <= i
        && refs
            .iter()
            .enumerate()
            .all(|(pos, r)| r.as_u64() == Some((i - refs.len() + pos) as u64))
}

#[derive(Clone, Copy)]
pub struct Reader<'a> {
    rest: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn frame(data: &'a [u8]) -> Result<Self> {
        let n = data.len();
        if !(12..1 << 24).contains(&n)
            || data[..4] != ((n - 4) as u32).to_le_bytes()
            || data[4..8] != HEAD
            || data[8..12] != ((n - 12) as u32).to_be_bytes()
        {
            return Err(BAD);
        }
        Ok(Self {
            rest: &data[12..],
            pos: 12,
        })
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (body, rest) = self.rest.split_at_checked(n).ok_or((27, self.pos))?;
        self.rest = rest;
        self.pos += n;
        Ok(body)
    }

    fn byte(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn number(&mut self) -> Result<u64> {
        let mut n = 0;
        for shift in (0..64).step_by(7) {
            let b = self.byte()?;
            if (shift == 63 && b > 1) || (shift > 0 && b == 0) {
                return Err((27, self.pos - 1));
            }
            n |= u64::from(b & 127) << shift;
            if b < 128 {
                return Ok(n);
            }
        }
        Err((27, self.pos))
    }

    pub fn size(&mut self, cap: usize) -> Result<usize> {
        let n = self.number()?;
        if n > cap as u64 {
            return Err((4, self.pos));
        }
        Ok(n as usize)
    }

    pub fn bytes(&mut self, cap: usize) -> Result<&'a [u8]> {
        let n = self.size(cap)?;
        self.take(n)
    }

    fn reference(&mut self, i: usize) -> Result<usize> {
        let back = self.size(i)?;
        i.checked_sub(back + 1).ok_or((23, i))
    }

    pub fn block(&mut self) -> Result<Block> {
        let pin = self.take(32)?.try_into().map_err(|_| BAD)?;
        let count = self.size(GRAPH)?;
        if count == 0 {
            return Err((4, self.pos));
        }
        let mut body = Vec::with_capacity(count);
        let mut params = Vec::new();
        let mut budget = 1 << 22;
        let mut references: usize = 1 << 19;
        for i in 0..count {
            let tag = self.byte()?;
            let node = match tag {
                0..=7 => {
                    let ty = tag % 4;
                    let value = if ty == 0 {
                        Value::from(self.number()?)
                    } else {
                        let word = self.bytes(budget.min(wtn_zyme::LIMIT))?;
                        budget -= word.len();
                        Value::Array(word.iter().copied().map(Value::from).collect())
                    };
                    if tag < 4 {
                        Value::Array(vec![0.into(), ty.into(), value])
                    } else {
                        params.push(value);
                        json!([1, ty])
                    }
                }
                8 | 9 => json!([tag - 6, self.reference(i)?]),
                10 | 11 => {
                    let key = if tag == 10 {
                        let raw = self.bytes(budget.min(wtn_zyme::LIMIT))?;
                        budget -= raw.len();
                        Value::Array(raw.iter().copied().map(Value::from).collect())
                    } else {
                        Value::from(self.byte()?)
                    };
                    let n = self.size(if tag == 10 { GRAPH } else { 7 })?;
                    references = references.checked_sub(n).ok_or((4, i))?;
                    let mut refs = Vec::with_capacity(n);
                    for _ in 0..n {
                        refs.push(Value::from(self.reference(i)?))
                    }
                    if tag == 11 && adjacent(byte(&key)?, &refs, i) {
                        return Err((27, i));
                    }
                    Value::Array(vec![(tag - 6).into(), key, Value::Array(refs)])
                }
                12..=163 => {
                    let arity = ((tag - 12) % 8) as usize;
                    let start = i.checked_sub(arity).ok_or((23, i))?;
                    let refs = Value::Array((start..i).map(Value::from).collect());
                    Value::Array(vec![5.into(), ((tag - 12) / 8).into(), refs])
                }
                _ => return Err((27, i)),
            };
            body.push(node);
        }
        Ok((
            pin,
            Value::Array(vec![1.into(), Value::Array(body)]),
            Value::Array(params),
        ))
    }

    pub fn step(&mut self) -> Result<(u8, u8, usize)> {
        let w = self.size(4 * TOP - 1)?;
        Ok(((w & 1) as u8, ((w >> 1) & 1) as u8, w >> 2))
    }

    pub fn done(self) -> Result<()> {
        if self.rest.is_empty() {
            Ok(())
        } else {
            Err((27, self.pos))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indices() {
        let mut out = Encoder::new();
        for value in 0..TOP * 4 {
            out.number(value as u64)
        }
        let packet = out.finish().unwrap();
        let mut src = Reader::frame(&packet).unwrap();
        for i in 0..TOP {
            for kind in 0..=1 {
                for cond in 0..=1 {
                    assert_eq!(src.step().unwrap(), (cond, kind, i))
                }
            }
        }
        src.done().unwrap();
    }

    #[test]
    fn boundaries() {
        for shift in 0..64 {
            let n = 1u64 << shift;
            for x in [0, n - 1, n, n + 1, u64::MAX] {
                let mut out = Encoder::new();
                out.number(x);
                let data = out.finish().unwrap();
                let mut r = Reader::frame(&data).unwrap();
                assert_eq!(r.number().unwrap(), x);
                r.done().unwrap();
                for end in 0..data.len() {
                    assert!(Reader::frame(&data[..end]).is_err())
                }
            }
        }
        for body in [
            vec![128, 0],
            vec![255, 0],
            vec![255; 10],
            vec![255; 9],
            vec![128; 11],
            [&[128; 9][..], &[2]].concat(),
        ] {
            let mut out = Encoder::new();
            out.0.extend(body);
            let data = out.finish().unwrap();
            assert!(Reader::frame(&data).unwrap().number().is_err())
        }
    }

    #[test]
    fn graph() {
        let program = json!([
            1,
            [
                [0, 1, [112]],
                [1, 0],
                [5, 1, [0, 1]],
                [0, 0, 3],
                [5, 3, [0, 3]],
                [1, 3],
                [3, 5],
                [2, 5],
                [0, 2, [120]],
                [5, 4, [8, 0, 3, 6]],
                [4, [10, 0, 10, 1, 32, 48], [1, 3]],
                [5, 0, [0, 10]]
            ]
        ]);
        let args = json!([u64::MAX, [255, 0, 8]]);
        let block = ([11; 32], program, args);
        let mut target = Encoder::new();
        target.block(block.clone()).unwrap();
        let packet = target.finish().unwrap();
        let mut src = Reader::frame(&packet).unwrap();
        assert_eq!(block, src.block().unwrap());
        src.done().unwrap();
        let bad = ([0; 32], json!([1, [[1, 0], [2, u64::MAX]]]), json!([0]));
        assert!(Encoder::new().block(bad).is_err())
    }

    #[test]
    fn graph_limits() {
        let mut packet = Encoder::new();
        for nodes in [
            vec![0],
            vec![1, 164],
            vec![1, 9, 0],
            vec![1, 13],
            vec![1, 0, 128, 0],
            vec![1, 11, 17, 0],
            vec![129, 32],
        ] {
            packet.0.truncate(12);
            packet.0.extend([0; 32]);
            packet.0.extend(nodes);
            let data = Encoder(packet.0.clone()).finish().unwrap();
            assert!(Reader::frame(&data).unwrap().block().is_err());
        }
    }
}
