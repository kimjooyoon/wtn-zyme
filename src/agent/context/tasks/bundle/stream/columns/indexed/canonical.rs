use super::{Index, Value, group};
use std::hash::{BuildHasher, RandomState};

#[derive(Clone, Copy)]
struct Cursor<'a>(&'a [u8]);

impl Cursor<'_> {
    fn pop(&mut self) -> Option<u8> {
        let (&b, tail) = self.0.split_first()?;
        self.0 = tail;
        Some(b)
    }

    fn number(&mut self) -> Option<u64> {
        let b = self.pop()?;
        if b == b'0' {
            return Some(0);
        }
        if !b.is_ascii_digit() {
            return None;
        }
        let mut n = u64::from(b - b'0');
        while let Some((&c, tail)) = self.0.split_first()
            && c.is_ascii_digit()
        {
            n = n.checked_mul(10)?.checked_add(u64::from(c - b'0'))?;
            self.0 = tail;
        }
        Some(n)
    }

    fn integers(&mut self) -> Option<Vec<Value>> {
        let mut buf = [0u64; 8];
        for i in 0..buf.len() {
            buf[i] = self.number()?;
            match self.pop()? {
                b']' => return Some(buf[..=i].iter().copied().map(Value::from).collect()),
                b',' => (),
                _ => return None,
            }
        }
        None
    }

    fn array(&mut self, depth: u8) -> Option<Value> {
        let next = depth.checked_sub(1)?;
        self.pop()?;
        if self.0.first() == Some(&b']') {
            self.pop()?;
            return Some(Value::Array(Vec::new()));
        }
        if self.0.first()?.is_ascii_digit() {
            let mut cursor = *self;
            if let Some(values) = cursor.integers() {
                *self = cursor;
                return Some(Value::Array(values));
            }
        }
        let mut values = Vec::new();
        loop {
            values.push(self.value(next)?);
            match self.pop()? {
                b']' => break,
                b',' => (),
                _ => return None,
            }
        }
        if values.capacity() > values.len() + 1 {
            values.shrink_to_fit();
        }
        Some(Value::Array(values))
    }

    fn object(&mut self, depth: u8) -> Option<Value> {
        let next = depth.checked_sub(1)?;
        self.pop()?;
        let mut map = serde_json::Map::new();
        if self.0.first() == Some(&b'}') {
            self.pop()?;
            return Some(Value::Object(map));
        }
        loop {
            if self.0.first() != Some(&b'"') {
                return None;
            }
            let Value::String(key) = self.value(next)? else {
                return None;
            };
            if self.pop()? != b':' || map.keys().next_back().is_some_and(|k| k >= &key) {
                return None;
            }
            map.insert(key, self.value(next)?);
            match self.pop()? {
                b',' => (),
                b'}' => return Some(Value::Object(map)),
                _ => return None,
            }
        }
    }

    fn value(&mut self, depth: u8) -> Option<Value> {
        match self.0.first()? {
            b'0'..=b'9' => self.number().map(Value::from),
            b'[' => self.array(depth),
            b'{' => self.object(depth),
            b'"' => {
                let body = &self.0[1..];
                let n = body
                    .iter()
                    .position(|c| matches!(c, 0..=31 | b'"' | b'\\'))?;
                if body[n] != b'"' {
                    return None;
                }
                self.0 = &body[n + 1..];
                Some(Value::String(
                    std::str::from_utf8(&body[..n]).ok()?.to_owned(),
                ))
            }
            b't' => {
                self.0 = self.0.strip_prefix(b"true")?;
                Some(Value::Bool(true))
            }
            b'f' => {
                self.0 = self.0.strip_prefix(b"false")?;
                Some(Value::Bool(false))
            }
            b'n' => {
                self.0 = self.0.strip_prefix(b"null")?;
                Some(Value::Null)
            }
            _ => None,
        }
    }
}

struct Window<'a> {
    source: &'a [u8],
    ends: Vec<u32>,
    buckets: Vec<u16>,
    state: RandomState,
    slots: usize,
}

impl<'a> Window<'a> {
    fn new(source: &'a [u8], slots: usize) -> Self {
        let mut ends = Vec::with_capacity(slots + 1);
        ends.push(0);
        Self {
            source,
            ends,
            buckets: vec![u16::MAX; (slots + slots / 2 + 1).next_power_of_two()],
            state: RandomState::new(),
            slots,
        }
    }

    fn bytes(&self, id: usize) -> Option<&'a [u8]> {
        let begin = *self.ends.get(id)? as usize;
        let end = *self.ends.get(id + 1)? as usize;
        self.source.get(begin..end.checked_sub(1)?)
    }

    fn insert(&mut self, id: usize, end: usize) -> Option<()> {
        let key = self.source.get(*self.ends.get(id)? as usize..end)?;
        let mask = self.buckets.len().checked_sub(1)?;
        let mut slot = self.state.hash_one(key) as usize & mask;
        for _ in 0..self.buckets.len() {
            let prior = self.buckets[slot];
            if prior == u16::MAX {
                self.buckets[slot] = id as u16;
                self.ends.push((end + 1) as u32);
                if id + 1 == self.slots {
                    self.buckets = Vec::new();
                }
                return Some(());
            }
            if self.bytes(prior as usize)? == key {
                return None;
            }
            slot = (slot + 1) & mask;
        }
        None
    }

    fn read(&mut self, id: usize) -> Option<(Value, u32)> {
        let start = *self.ends.get(id)? as usize;
        if id + 1 < self.ends.len() {
            let raw = self.bytes(id)?;
            let mut cur = Cursor(raw);
            let v = cur.value(48)?;
            return cur.0.is_empty().then_some((v, raw.len() as u32));
        }
        let mut cur = Cursor(self.source.get(start..)?);
        let v = cur.value(48)?;
        super::plain(std::slice::from_ref(&v))?;
        let end = self.source.len() - cur.0.len();
        if id + 1 == self.slots {
            if cur.0 != b"]" {
                return None;
            }
        } else if cur.0.first() != Some(&b',') {
            return None;
        }
        self.insert(id, end)?;
        Some((v, (end - start) as u32))
    }
}

pub(super) fn run(body: &[u8], cap: usize) -> Option<Vec<u8>> {
    let prefix = std::str::from_utf8(body).ok()?.strip_prefix("[64,118,\"")?;
    let (header, tail) = prefix.split_once("\",")?;
    let (n, tail) = tail.split_once(",\"")?;
    let (ids, bank) = tail.split_once("\",[")?;
    let slots = serde_json::from_str(n).ok()?;
    let index = Index::layout(group::parse(header)?, slots, ids, cap)?;
    let mut window = Window::new(bank.as_bytes(), slots);
    let reply = index.fold(true, |i| window.read(i))?;
    (window.ends.len() == slots + 1 && window.ends.last().copied()? as usize == bank.len())
        .then_some(reply)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn parsed(raw: &[u8]) -> Option<Value> {
        let mut c = Cursor(raw);
        let v = c.value(48)?;
        c.0.is_empty().then_some(v)
    }
    #[test]
    fn accepted_values_are_exact_and_canonical_even_when_a_byte_changes() {
        for v in [
            json!([u64::MAX, 0, 17, 92, 3, 9, 4, 56]),
            json!([0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]),
            json!([[],{},[false,true,null],{"hex":"aa","x":[1,0,"a"]}]),
            json!({"y":"a,b[]:01","z":{"r":[false,17,true]}}),
        ] {
            let raw = serde_json::to_vec(&v).unwrap();
            assert_eq!(parsed(&raw), Some(v));
            for i in 0..raw.len() {
                for b in [
                    0, 9, 31, b'"', b'\\', b':', b',', b'0', b'1', b'9', b'a', b'e', b'[', b']',
                    b'{', b'}', 127, 128, 255,
                ] {
                    let mut w = raw.clone();
                    w[i] = b;
                    if let Some(y) = parsed(&w) {
                        assert_eq!(serde_json::to_vec(&y).unwrap(), w);
                        assert_eq!(serde_json::from_slice::<Value>(&w).unwrap(), y);
                    }
                }
            }
        }
        for r in [
            "01",
            "1.0",
            "-1",
            "18446744073709551616",
            "[1,]",
            r#"{"x":1,"x":2}"#,
            r#"{"z":1,"a":2}"#,
            r#""\u0061""#,
        ] {
            assert!(parsed(r.as_bytes()).is_none(), "{r}");
        }
        let deep = format!("{}0{}", "[".repeat(49), "]".repeat(49));
        assert!(parsed(deep.as_bytes()).is_none());
    }

    #[test]
    fn page_reload_rechecks_the_whole_span_and_global_duplicates_are_rejected() {
        let mut w = Window::new(br#"[1,2],true,{"hex":"01"},[1,2]]"#, 4);
        let first = w.read(0).unwrap();
        assert!(w.read(2).is_none());
        let second = w.read(1).unwrap();
        let third = w.read(2).unwrap();
        assert_eq!(w.read(0).unwrap(), first);
        assert_eq!(w.read(2).unwrap(), third);
        assert_eq!(w.read(1).unwrap(), second);
        assert!(w.read(3).is_none());
        assert!(Window::new(br#"{"2":[] }]"#, 1).read(0).is_none());
        assert!(Window::new(br#"{"2":[]}]"#, 1).read(0).is_none());
    }
}
