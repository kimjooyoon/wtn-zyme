use crate::{Result, Value};

fn fields(value: &Value) -> usize {
    match value {
        Value::Object(m) => m.len() + m.values().map(fields).sum::<usize>(),
        Value::Array(a) => a.iter().map(fields).sum(),
        _ => 0,
    }
}

pub(crate) fn record(raw: &[u8]) -> Result<Value> {
    let value: Value = serde_json::from_slice(raw)?;
    let mut quoted = false;
    let mut count = 0;
    let mut bytes = raw.iter();
    while let Some(&byte) = bytes.next() {
        match byte {
            b'"' => quoted = !quoted,
            b'\\' if quoted => {
                let _ = bytes.next();
            }
            b':' if !quoted => count += 1,
            _ => {}
        }
    }
    if count != fields(&value) {
        return Err("duplicate_key".into());
    }
    Ok(value)
}

pub(crate) fn digest(value: &Value) -> bool {
    value.as_str().is_some_and(|s| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}
