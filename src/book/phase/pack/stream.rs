use super::super::{Compiled, post, render};
use super::{Fold, OP, Packed, bytes, view};
use crate::agent::Reply;
use serde::{
    Deserialize,
    de::{Error, SeqAccess, Visitor},
};

struct Ordered(Packed);

impl<'de> Deserialize<'de> for Ordered {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Ids;
        impl<'de> Visitor<'de> for Ids {
            type Value = Ordered;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("u16[]")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Ordered, A::Error> {
                let first = seq
                    .next_element::<u16>()?
                    .ok_or_else(|| Error::custom("empty"))?;
                let mut fold = Fold::start(first);
                while let Some(id) = seq.next_element::<u16>()? {
                    if !fold.push(id) {
                        return Err(Error::custom("ordered"));
                    }
                }
                fold.finish()
                    .map(Ordered)
                    .ok_or_else(|| Error::custom("tail"))
            }
        }
        d.deserialize_seq(Ids)
    }
}

struct Explicit(Vec<u8>);

impl<'de> Deserialize<'de> for Explicit {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Rows;
        impl<'de> Visitor<'de> for Rows {
            type Value = Explicit;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("span[]")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Explicit, A::Error> {
                use super::{HEAD, Span, WIDTH};
                let mut frame = Vec::with_capacity(HEAD + WIDTH);
                frame.resize(HEAD, 0);
                while let Some((start, step, len, weight)) =
                    seq.next_element::<(u16, i32, u16, u16)>()?
                {
                    if frame.len() == super::super::MAX_FRAME {
                        return Err(Error::custom("spans"));
                    }
                    Span {
                        start,
                        step,
                        len,
                        weight,
                    }
                    .write(&mut frame);
                }
                Ok(Explicit(frame))
            }
        }
        d.deserialize_seq(Rows)
    }
}

fn explicit(input: &[u8]) -> Option<Reply> {
    let (64, 112, rev, mask, Explicit(mut frame), cap) =
        serde_json::from_slice::<(u8, u8, &str, u8, Explicit, u64)>(input).ok()?
    else {
        return None;
    };
    if rev.len() != 64 {
        return None;
    }
    let pin = post::revision(&rev.into()).ok()?;
    frame[..3].copy_from_slice(&[112, 1, mask]);
    frame[3..super::HEAD].copy_from_slice(&pin);
    Compiled::new(frame, &pin, cap).ok().map(Reply::Phase)
}

type Query<'a> = (u8, u8, &'a str, u8, (u8, Ordered));

pub(crate) fn wire(input: &[u8]) -> Option<Reply> {
    if input.starts_with(b"[64,123,[") {
        let (64, OP, Ordered(p), limit) =
            serde_json::from_slice::<(u8, u8, Ordered, u64)>(input).ok()?
        else {
            return None;
        };
        return view(p, limit).ok().map(Reply::Json);
    }
    let (pin, mask, p, limit) = if input.starts_with(b"[64,112,\"") {
        const SELECTOR: usize = b"[64,112,\"".len() + 64 + b"\",1,".len();
        if input.get(SELECTOR..).is_some_and(|s| s.starts_with(b"[[")) {
            return explicit(input);
        }
        let (64, 112, pin, mask, (OP, Ordered(p)), limit) =
            serde_json::from_slice::<(u8, u8, &str, u8, (u8, Ordered), u64)>(input).ok()?
        else {
            return None;
        };
        (pin, mask, p, Some(limit))
    } else if input.starts_with(b"[64,115,\"") {
        let (64, 115, pin, mask, (OP, Ordered(p))) =
            serde_json::from_slice::<Query<'_>>(input).ok()?
        else {
            return None;
        };
        (pin, mask, p, None)
    } else {
        return None;
    };
    if pin.len() != 64 || !(1..=7).contains(&mask) {
        return None;
    }
    let pin = post::revision(&pin.into()).ok()?;
    let frame = bytes(p, &pin, mask);
    match limit {
        Some(cap) => Compiled::new(frame, &pin, cap).ok().map(Reply::Phase),
        None => render::layout(&pin, &frame).ok().map(Reply::Json),
    }
}

#[cfg(test)]
#[path = "wire_tests.rs"]
mod tests;
