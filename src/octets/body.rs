use super::*;
use std::borrow::Cow;

struct Decoder {
    bytes: Vec<u8>,
    digits: usize,
}

impl Decoder {
    fn new(size: usize) -> Self {
        let capacity = if size <= LIMIT { size } else { 0 };
        Self {
            bytes: vec![0; capacity],
            digits: 0,
        }
    }

    fn append(&mut self, chunk: &str) -> Option<()> {
        if !(1..=2 * LIMIT).contains(&chunk.len()) {
            return None;
        }
        for c in chunk.bytes() {
            let value = nibble(c)?;
            if let Some(slot) = self.bytes.get_mut(self.digits / 2) {
                *slot = (*slot << 4) | value;
            }
            self.digits += 1;
        }
        Some(())
    }

    fn finish(self) -> Option<Vec<u8>> {
        (self.digits == 2 * self.bytes.len()).then_some(self.bytes)
    }
}

fn raw(v: &Value) -> Option<Vec<u8>> {
    let s = v.as_str()?;
    let mut decoder = Decoder::new(s.len() / 2);
    decoder.append(s)?;
    decoder.finish()
}

pub(super) fn denial(v: &Value) -> Option<Identity<'_>> {
    let obj = v.as_object()?;
    let label = match (obj.get("withheld"), obj.get("refusal")) {
        (Some(_), None) => "withheld",
        (None, Some(_)) => "refusal",
        _ => return None,
    };
    if obj.len() > 6 || v[label] != "not_paid" {
        return None;
    }
    for (key, field) in obj {
        match key.as_str() {
            k if k == label => (),
            "bytes" | "sha256" => (),
            "proof" if fingerprint(field.as_str()?.strip_prefix("check-")?) => (),
            "message" | "rules" if label == "refusal" && field.as_str()?.len() <= 8192 => (),
            _ => return None,
        }
    }
    Identity::new(&v["bytes"], &v["sha256"])
}

pub(super) enum Reply<'a> {
    Original(Cow<'a, [u8]>),
    Display,
    Withheld,
}

impl<'a> Reply<'a> {
    pub(super) fn parse(v: &'a Value) -> Option<Self> {
        let [mode, value] = row(v)?;
        let original = match mode.as_str()? {
            "original" => true,
            "display" => false,
            _ => return None,
        };
        Self::decode(value, original)
    }

    pub(super) fn decode(value: &'a Value, original: bool) -> Option<Self> {
        if let Some(text) = value.as_str() {
            let max = if original { LIMIT } else { LIMIT * 2 };
            return (1..=max).contains(&text.len()).then_some({
                if original {
                    Self::Original(Cow::Borrowed(text.as_bytes()))
                } else {
                    Self::Display
                }
            });
        }
        if original && value.as_object()?.len() == 1 {
            let bytes = raw(value.get("hex")?)?;
            return std::str::from_utf8(&bytes)
                .is_err()
                .then_some(Self::Original(Cow::Owned(bytes)));
        }
        denial(value)?;
        Some(Self::Withheld)
    }
}

pub(super) fn compare(source: &Value, approved: &Value, reply: &Value) -> Option<Value> {
    let key = Source::parse(source)?;
    let want = raw(approved)?;
    key.at(want.len())?;
    Some(match Reply::parse(reply)? {
        Reply::Original(bytes) => {
            key.at(bytes.len())?;
            let verdict = if bytes.as_ref() == want {
                "equal"
            } else {
                "different"
            };
            json!([source, verdict, [bytes.len(), digest(&bytes)]])
        }
        Reply::Display => json!([source, "original_read_needed"]),
        Reply::Withheld => json!([source, "withheld"]),
    })
}

pub(super) fn assemble(
    source: &Value,
    reply: Option<&Value>,
    size: &Value,
    parts: &Value,
) -> Option<Value> {
    let key = Source::parse(source)?;
    let expected = number(size)?;
    let token = match reply {
        Some(v) => Some(number(v).filter(|n| *n != 0)?),
        None => None,
    };
    let pieces = rows(parts, 1, if token.is_some() { 2 * LIMIT } else { LIMIT })?;
    let mut decoder = Decoder::new(expected);
    for part in pieces {
        let chunk = match (token, part.as_array()?.as_slice()) {
            (Some(id), [ref_id, cut, data])
                if number(ref_id)? == id && number(cut)? == decoder.digits =>
            {
                data.as_str()?
            }
            (None, [cut, data])
                if number(cut)? == decoder.digits / 2 && data.as_str()?.len().is_multiple_of(2) =>
            {
                data.as_str()?
            }
            _ => return None,
        };
        decoder.append(chunk)?;
    }
    if !decoder.digits.is_multiple_of(2) {
        return None;
    }
    let Some(bytes) = decoder.finish() else {
        return Some(hold("length"));
    };
    let valid = std::str::from_utf8(&bytes).is_ok();
    Some(json!([
        source,
        key.at(expected)?,
        [bytes, expected, valid],
        digest(&bytes)
    ]))
}

pub(super) fn review(body: &Value, kind: &Value) -> Option<Value> {
    let [octets, size, valid] = row(body)?;
    let data = rows(octets, 1, LIMIT)?;
    if data.len() != number(size)? {
        return None;
    }
    let bytes = data
        .iter()
        .map(|b| u8::try_from(b.as_u64()?).ok())
        .collect::<Option<Vec<_>>>()?;
    let text = std::str::from_utf8(&bytes).ok();
    if text.is_some() != valid.as_bool()? {
        return None;
    }
    Some(match (kind.as_str()?, text) {
        ("text" | "auto", Some(s)) => json!(["text", s]),
        ("text", None) => hold("invalid_utf8"),
        ("digest" | "auto", _) => json!(["digest", digest(&bytes)]),
        _ => return None,
    })
}
