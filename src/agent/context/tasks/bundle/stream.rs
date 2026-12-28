use super::{BYTES, Value, run};
use serde::{
    Deserialize, Deserializer,
    de::{Error, SeqAccess, Visitor},
};
use std::{collections::HashMap, fmt, io, ops::Range};
mod columns;

struct Capped<'a, const TIGHT: bool> {
    bytes: &'a mut Vec<u8>,
    limit: usize,
}

fn room(out: &mut Vec<u8>, extra: usize, limit: usize) {
    let needed = out.len() + extra + 5;
    if needed > out.capacity() {
        let grow = out.capacity() + out.capacity() / 4;
        let size = needed.max(grow).next_multiple_of(128).min(limit);
        out.reserve_exact(size - out.len());
    }
}

impl<const TIGHT: bool> io::Write for Capped<'_, TIGHT> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.bytes.len() + buf.len() > self.limit {
            return Err(io::ErrorKind::WriteZero.into());
        }
        if TIGHT {
            room(self.bytes, buf.len(), self.limit + 2);
        }
        self.bytes.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct Batch<K = Box<[u8]>> {
    rows: usize,
    unshared: usize,
    remaining: usize,
    limit: usize,
    key: Vec<u8>,
    memo: HashMap<K, Range<usize>>,
    output: Vec<u8>,
}

impl<K> Batch<K> {
    fn new(limit: usize) -> Self {
        Self::start(limit, Vec::with_capacity(7))
    }

    fn start(limit: usize, mut output: Vec<u8>) -> Self {
        output.extend_from_slice(b"[71,0,[");
        Self {
            rows: 0,
            unshared: 0,
            remaining: BYTES - 2,
            limit,
            key: Vec::new(),
            memo: HashMap::new(),
            output,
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

    fn repeat<const TIGHT: bool>(&mut self, range: Range<usize>) -> Option<()> {
        if self.output.len() + range.len() > self.limit - 2 {
            return None;
        }
        if TIGHT {
            room(&mut self.output, range.len(), self.limit);
        }
        self.output.extend_from_within(range);
        Some(())
    }

    fn sink<const TIGHT: bool>(&mut self) -> Capped<'_, TIGHT> {
        Capped {
            bytes: &mut self.output,
            limit: self.limit - 2,
        }
    }

    fn finish(self) -> Option<Reply> {
        self.finish_at(0)
    }

    fn finish_at(mut self, base: usize) -> Option<Reply> {
        let count = (self.memo.len() + self.unshared).to_string();
        if self.rows == 0 || self.output.len() + count.len() + 1 > self.limit {
            return None;
        }
        self.output.splice(base + 4..base + 5, count.bytes());
        self.output.extend_from_slice(b"]]");
        Some(Reply(self.output))
    }
}

impl<'a> Batch<&'a [u8]> {
    fn indexed(
        &mut self,
        row: &'a [u8],
        unique: bool,
        make: impl FnOnce() -> Option<Value>,
    ) -> Option<()> {
        use std::io::Write;
        if !unique && let Some(range) = self.memo.get(row) {
            return self.repeat::<true>(range.clone());
        }
        let start = self.output.len();
        let data = make()?;
        let mut sink = self.sink::<true>();
        sink.write_all(br#"[{"authority":"none","dispatch":false,"preview":"#)
            .ok()?;
        serde_json::to_writer(&mut sink, &data).ok()?;
        sink.write_all(b"}]").ok()?;
        if unique {
            self.unshared += 1;
        } else {
            self.memo.insert(row, start..self.output.len());
        }
        Some(())
    }
}

impl Batch {
    fn push(
        &mut self,
        row: &Value,
        extra: usize,
        make: impl FnOnce() -> Option<Value>,
    ) -> Option<()> {
        self.charge(extra)?;
        self.key.clear();
        let key = Capped::<false> {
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
            return self.repeat::<false>(range.clone());
        }
        {
            let data = make()?;
            serde_json::to_writer(self.sink::<false>(), &data).ok()?;
            self.memo
                .insert(self.key.as_slice().into(), start..self.output.len());
        }
        Some(())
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
