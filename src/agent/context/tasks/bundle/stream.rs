use super::{BYTES, Value, run};
use serde::{
    Deserialize, Deserializer,
    de::{Error, SeqAccess, Visitor},
};
use std::{collections::HashMap, fmt, io, ops::Range};
mod columns;

struct Capped<'a> {
    bytes: &'a mut Vec<u8>,
    limit: usize,
}

impl io::Write for Capped<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.bytes.len() + buf.len() > self.limit {
            return Err(io::ErrorKind::WriteZero.into());
        }
        self.bytes.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct Batch {
    rows: usize,
    remaining: usize,
    limit: usize,
    key: Vec<u8>,
    memo: HashMap<Box<[u8]>, Range<usize>>,
    output: Vec<u8>,
}

impl Batch {
    fn new(limit: usize) -> Self {
        Self {
            rows: 0,
            remaining: BYTES - 2,
            limit,
            key: Vec::new(),
            memo: HashMap::new(),
            output: b"[71,0,[".to_vec(),
        }
    }

    fn charge(&mut self, extra: usize) -> Option<()> {
        if self.rows == 512 {
            return None;
        }
        self.remaining = self.remaining.checked_sub(extra)?;
        if self.rows != 0 {
            self.remaining = self.remaining.checked_sub(1)?;
            self.output.push(b',');
        }
        self.rows += 1;
        Some(())
    }

    fn push(
        &mut self,
        row: &Value,
        extra: usize,
        make: impl FnOnce() -> Option<Value>,
    ) -> Option<()> {
        self.charge(extra)?;
        self.key.clear();
        let key = Capped {
            bytes: &mut self.key,
            limit: self.remaining,
        };
        serde_json::to_writer(key, row).ok()?;
        self.remaining -= self.key.len();
        self.emit(make)
    }

    fn emit(&mut self, make: impl FnOnce() -> Option<Value>) -> Option<()> {
        let start = self.output.len();
        if let Some(range) = self.memo.get(self.key.as_slice()) {
            if start + range.len() > self.limit - 2 {
                return None;
            }
            self.output.extend_from_within(range.clone());
        } else {
            let data = make()?;
            let sink = Capped {
                bytes: &mut self.output,
                limit: self.limit - 2,
            };
            serde_json::to_writer(sink, &data).ok()?;
            self.memo
                .insert(self.key.as_slice().into(), start..self.output.len());
        }
        Some(())
    }

    fn finish(mut self) -> Option<Reply> {
        let count = self.memo.len().to_string();
        if self.rows == 0 || self.output.len() + count.len() + 1 > self.limit {
            return None;
        }
        self.output.splice(4..5, count.bytes());
        self.output.extend_from_slice(b"]]");
        Some(Reply(self.output))
    }
}

struct Reply(Vec<u8>);

impl<'de> Visitor<'de> for Batch {
    type Value = Reply;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("task rows")
    }

    fn visit_seq<A: SeqAccess<'de>>(mut self, mut seq: A) -> Result<Reply, A::Error> {
        while let Some(row) = seq.next_element::<Value>()? {
            self.push(&row, 0, || run(&row).ok())
                .ok_or_else(|| A::Error::custom("task row"))?;
        }
        self.finish().ok_or_else(|| A::Error::custom("batch size"))
    }
}

impl<'de> Deserialize<'de> for Reply {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_seq(Batch::new(BYTES))
    }
}

pub(crate) fn stream(frame: &[u8]) -> Option<Vec<u8>> {
    if !frame.starts_with(b"[71,[") {
        return None;
    }
    let (71, Reply(output)) = serde_json::from_slice::<(u8, Reply)>(frame).ok()? else {
        return None;
    };
    Some(output)
}
