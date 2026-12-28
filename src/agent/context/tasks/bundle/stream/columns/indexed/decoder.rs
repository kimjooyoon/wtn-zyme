use super::{Agent, BYTES, Index, canonical, group};
use serde::{
    Deserializer,
    de::{DeserializeSeed, Error, SeqAccess, Visitor},
};
use std::fmt;

struct Frame<'a>(usize, &'a [u8], bool);

struct Input<'a>(Index, &'a [u8]);

impl<'de> DeserializeSeed<'de> for Input<'_> {
    type Value = Vec<u8>;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
        d.deserialize_seq(self)
    }
}
impl<'de> Visitor<'de> for Input<'_> {
    type Value = Vec<u8>;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("dictionary")
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let result = self
            .0
            .evaluate(self.1, || seq.next_element().ok().flatten())
            .ok_or_else(|| A::Error::custom("cell"))?;
        if seq.next_element::<serde::de::IgnoredAny>()?.is_some() {
            return Err(A::Error::custom("unused"));
        }
        Ok(result)
    }
}
impl<'de> Visitor<'de> for Frame<'_> {
    type Value = Vec<u8>;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("109")
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let bad = || A::Error::custom("index");
        if seq.next_element::<u8>()? != Some(64)
            || seq.next_element::<u8>()? != Some(if self.2 { 118 } else { 109 })
        {
            return Err(bad());
        }
        let plan = if self.2 {
            let header = seq.next_element::<String>()?.ok_or_else(bad)?;
            let count = seq.next_element()?.ok_or_else(bad)?;
            let data = seq.next_element::<String>()?.ok_or_else(bad)?;
            Index::layout(group::parse(&header).ok_or_else(bad)?, count, &data, self.0)
        } else {
            let code = seq.next_element()?.ok_or_else(bad)?;
            let count = seq.next_element()?.ok_or_else(bad)?;
            let data = seq.next_element::<String>()?.ok_or_else(bad)?;
            Index::new(code, count, &data, self.0)
        }
        .ok_or_else(bad)?;
        let bytes = seq
            .next_element_seed(Input(plan, self.1))?
            .ok_or_else(bad)?;
        if seq.next_element::<usize>()? != Some(self.0)
            || seq.next_element::<serde::de::IgnoredAny>()?.is_some()
        {
            return Err(bad());
        }
        Ok(bytes)
    }
}

impl Agent {
    pub fn stream_preview_group(wire: &[u8], window: bool) -> Option<Vec<u8>> {
        if !wire.starts_with(b"[64,118,") {
            return None;
        }
        decode(wire, Some(window))
    }
}

pub(in super::super) fn stream(wire: &[u8]) -> Option<Vec<u8>> {
    decode(wire, None)
}

fn decode(wire: &[u8], window: Option<bool>) -> Option<Vec<u8>> {
    if wire.len() > BYTES + 64
        || (wire.starts_with(b"[64,118,") && wire.trim_ascii_end().len() > BYTES)
    {
        return None;
    }
    let body = wire.trim_ascii_end().strip_suffix(b"]")?;
    let last = body.iter().rposition(|&b| b == b',')?;
    let cap = serde_json::from_slice(&body[last + 1..]).ok()?;
    if window != Some(false)
        && wire.starts_with(b"[64,118,")
        && wire[body.len() + 1..]
            .iter()
            .all(|&c| matches!(c, 9 | 10 | 13 | 32))
        && let Some(output) = canonical::run(&body[..last], cap)
    {
        return Some(output);
    }
    if window == Some(true) {
        return None;
    }
    let mut d = serde_json::Deserializer::from_slice(wire);
    let bank = wire
        .splitn(6, |&b| b == b',')
        .nth(5)
        .and_then(|v| v.strip_prefix(b"["))
        .unwrap_or_default();
    let out = d
        .deserialize_seq(Frame(cap, bank, wire.starts_with(b"[64,118,")))
        .ok()?;
    d.end().ok()?;
    Some(out)
}
