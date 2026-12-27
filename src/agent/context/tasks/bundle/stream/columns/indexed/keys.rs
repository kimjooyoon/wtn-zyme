use serde_json::Value;
use std::{borrow::Cow, collections::HashSet, io};

struct Match<'a>(&'a [u8]);

impl io::Write for Match<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 = self
            .0
            .strip_prefix(bytes)
            .ok_or(io::ErrorKind::InvalidData)?;
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(super) struct Keys<'a> {
    wire: &'a [u8],
    seen: HashSet<Cow<'a, [u8]>>,
}

impl<'a> Keys<'a> {
    pub(super) fn new(wire: &'a [u8], n: usize) -> Self {
        Self {
            wire,
            seen: HashSet::with_capacity(n),
        }
    }

    fn key(&mut self, value: &Value) -> Option<Cow<'a, [u8]>> {
        let mut rest = Match(self.wire);
        if !self.wire.is_empty()
            && serde_json::to_writer(&mut rest, value).is_ok()
            && matches!(rest.0.first(), Some(b',' | b']'))
        {
            let key = &self.wire[..self.wire.len() - rest.0.len()];
            self.wire = &rest.0[1..];
            return Some(Cow::Borrowed(key));
        }
        self.wire = &[];
        let mut out = Vec::new();
        serde_json::to_writer(&mut out, value).ok()?;
        Some(Cow::Owned(out))
    }

    pub(super) fn insert(&mut self, value: &Value) -> Option<u32> {
        let key = self.key(value)?;
        let len = u32::try_from(key.len()).ok()?;
        self.seen.insert(key).then_some(len)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn canonical_members_are_compared_across_storage_and_escapes() {
        for raw in [
            r#""a","\u0061"]"#,
            r#""\u0061","a"]"#,
            r#""a", "a"]"#,
            r#""a","a"]"#,
        ] {
            let mut keys = Keys::new(raw.as_bytes(), 2);
            assert_eq!(keys.insert(&json!("a")), Some(3));
            assert_eq!(keys.insert(&json!("a")), None);
        }
        let mut keys = Keys::new(br#"1,1.0,"1"]"#, 3);
        for (v, n) in [(json!(1), 1), (json!(1.0), 3), (json!("1"), 3)] {
            assert_eq!(keys.insert(&v), Some(n));
        }
        assert!(keys.seen.iter().all(|v| matches!(v, Cow::Borrowed(_))));
    }
}
