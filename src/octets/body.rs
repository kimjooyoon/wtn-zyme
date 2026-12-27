use super::*;
use std::borrow::Cow;

fn raw(v: &Value) -> Option<Vec<u8>> {
    let s = v.as_str()?;
    if !lower(s, 2 * LIMIT) {
        return None;
    }
    hex::decode(s).ok()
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
    if !(1..=LIMIT).contains(&expected) {
        return Some(hold("length"));
    }
    let mut digits = String::with_capacity(2 * expected);
    for part in pieces {
        let data = match (token, part.as_array()?.as_slice()) {
            (Some(id), [ref_id, cut, data])
                if number(ref_id)? == id && number(cut)? == digits.len() =>
            {
                data
            }
            (None, [cut, data])
                if number(cut)? == digits.len() / 2 && data.as_str()?.len().is_multiple_of(2) =>
            {
                data
            }
            _ => return None,
        };
        let chunk = data.as_str()?;
        if !lower(chunk, 2 * LIMIT) {
            return None;
        }
        if digits.len() + chunk.len() > 2 * expected {
            return Some(hold("length"));
        }
        digits.push_str(chunk);
    }
    let bytes = hex::decode(digits).ok()?;
    if bytes.len() != expected {
        return Some(hold("length"));
    }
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
