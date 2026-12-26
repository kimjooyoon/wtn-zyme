use super::{R, Value};
use serde::{
    Deserialize, Deserializer,
    de::{self, MapAccess, SeqAccess, Visitor},
};
use std::{fmt, fmt::Write};

#[derive(Default)]
pub(super) struct Tree {
    pub data: Value,
    pub order: Vec<Vec<String>>,
}
struct Reader;
impl<'de> Visitor<'de> for Reader {
    type Value = Tree;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("json")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<Tree, A::Error> {
        let mut values = serde_json::Map::new();
        let mut order = vec![vec![]];
        while let Some(key) = entries.next_key::<String>()? {
            if values.contains_key(&key) {
                return Err(de::Error::custom("duplicate"));
            }
            let child = entries.next_value::<Tree>()?;
            order[0].push(key.clone());
            order.extend(child.order);
            values.insert(key, child.data);
        }
        Ok(Tree {
            data: Value::Object(values),
            order,
        })
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Tree, A::Error> {
        let mut values = vec![];
        let mut order = vec![];
        while let Some(child) = seq.next_element::<Tree>()? {
            values.push(child.data);
            order.extend(child.order);
        }
        Ok(Tree {
            data: Value::Array(values),
            order,
        })
    }
    fn visit_bool<E>(self, v: bool) -> Result<Tree, E> {
        Ok(Tree::leaf(v))
    }
    fn visit_i64<E>(self, v: i64) -> Result<Tree, E> {
        Ok(Tree::leaf(v))
    }
    fn visit_u64<E>(self, v: u64) -> Result<Tree, E> {
        Ok(Tree::leaf(v))
    }
    fn visit_f64<E>(self, v: f64) -> Result<Tree, E> {
        Ok(Tree::leaf(v))
    }
    fn visit_str<E>(self, v: &str) -> Result<Tree, E> {
        Ok(Tree::leaf(v))
    }
    fn visit_unit<E>(self) -> Result<Tree, E> {
        Ok(Tree::default())
    }
}
impl<'de> Deserialize<'de> for Tree {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(Reader)
    }
}
impl Tree {
    fn leaf(v: impl Into<Value>) -> Self {
        Self {
            data: v.into(),
            ..Self::default()
        }
    }
}
fn decimal(s: &str) -> R<(bool, String, i64)> {
    let (body, exp) = match s.split_once(['e', 'E']) {
        Some((body, exponent)) => (body, exponent.parse::<i64>().map_err(|_| (13, 0))?),
        None => (s, 0),
    };
    let (whole, fraction) = body
        .trim_start_matches('-')
        .split_once('.')
        .unwrap_or((body.trim_start_matches('-'), ""));
    let digits = format!("{whole}{fraction}");
    let short = digits.trim_end_matches('0');
    let coefficient = short.trim_start_matches('0');
    let scale = if coefficient.is_empty() {
        0
    } else {
        exp.checked_add((digits.len() - short.len()) as i64 - fraction.len() as i64)
            .ok_or((13, 0))?
    };
    Ok((s.starts_with('-'), coefficient.to_owned(), scale))
}

fn exact_numbers(bytes: &[u8]) -> R<()> {
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                i += 1;
                while i < bytes.len() && bytes[i] != b'"' {
                    i += if bytes[i] == b'\\' { 2 } else { 1 };
                }
                i += 1;
            }
            b'-' | b'0'..=b'9' => {
                let start = i;
                while i < bytes.len()
                    && matches!(bytes[i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')
                {
                    i += 1;
                }
                let raw = std::str::from_utf8(&bytes[start..i]).map_err(|_| (13, start))?;
                if raw.contains(['.', 'e', 'E']) {
                    let value: serde_json::Number =
                        serde_json::from_str(raw).map_err(|_| (13, start))?;
                    if decimal(raw)? != decimal(&value.to_string())? {
                        return Err((13, start));
                    }
                } else if raw.len() >= 19
                    && raw.parse::<u64>().is_err()
                    && raw.parse::<i64>().is_err()
                {
                    return Err((13, start));
                }
            }
            _ => i += 1,
        }
    }
    Ok(())
}

pub(super) fn parse(bytes: &[u8]) -> R<Tree> {
    if bytes.len() > super::MAX {
        return Err((4, 0));
    }
    let tree: Tree = serde_json::from_slice(bytes).map_err(|_| (13, 0))?;
    exact_numbers(bytes)?;
    Ok(tree)
}

fn line(s: &mut String, depth: usize) {
    s.push('\n');
    for _ in 0..depth {
        s.push_str("  ")
    }
}

fn pretty(v: &Value, s: &mut String, d: usize) -> R<()> {
    if d > 96 || s.len() > super::MAX {
        return Err((4, d));
    }
    match v {
        Value::Object(m) if !m.is_empty() => {
            s.push('{');
            for (i, (k, v)) in m.iter().enumerate() {
                if i != 0 {
                    s.push(',')
                }
                line(s, d + 1);
                s.push_str(&serde_json::to_string(k).unwrap());
                s.push(':');
                pretty(v, s, d + 1)?;
            }
            line(s, d);
            s.push('}');
        }
        Value::Array(a) if !a.is_empty() => {
            if a.len() <= 12 && a.iter().all(|v| !v.is_array() && !v.is_object()) {
                let small = v.to_string();
                if small.len() <= 100 {
                    s.push_str(&small);
                    return Ok(());
                }
            }
            s.push('[');
            for (i, child) in a.iter().enumerate() {
                if i != 0 {
                    s.push(',')
                }
                line(s, d + 1);
                pretty(child, s, d + 1)?;
            }
            line(s, d);
            s.push(']');
        }
        _ => write!(s, "{v}").unwrap(),
    }
    Ok(())
}

fn fields(
    v: &Value,
    s: &mut String,
    d: usize,
    orders: &mut std::slice::Iter<Vec<String>>,
) -> R<()> {
    if d > 96 || s.len() > super::MAX {
        return Err((4, d));
    }
    match v {
        Value::Object(m) => {
            let keys = orders.next().ok_or((36, d))?;
            if keys.len() != m.len() {
                return Err((36, d));
            }
            s.push('{');
            for (i, k) in keys.iter().enumerate() {
                if i != 0 {
                    s.push(',')
                }
                if d == 0 {
                    s.push('\n')
                }
                s.push_str(&serde_json::to_string(k).unwrap());
                s.push(':');
                fields(m.get(k).ok_or((36, d))?, s, d + 1, orders)?;
            }
            if d == 0 {
                s.push('\n')
            }
            s.push('}');
        }
        Value::Array(a) => {
            s.push('[');
            for (i, item) in a.iter().enumerate() {
                if i != 0 {
                    s.push(',')
                }
                if d == 0 {
                    s.push('\n')
                }
                fields(item, s, d + 1, orders)?;
            }
            if d == 0 {
                s.push('\n')
            }
            s.push(']');
        }
        _ => write!(s, "{v}").unwrap(),
    }
    Ok(())
}

pub(super) fn render(doc: &Value, order: &Option<Vec<Vec<String>>>) -> R<Vec<u8>> {
    let mut s = String::new();
    if let Some(keys) = order {
        if !doc.is_object() && !doc.is_array() {
            return Err((27, 0));
        }
        let mut keys = keys.iter();
        fields(doc, &mut s, 0, &mut keys)?;
        if keys.next().is_some() {
            return Err((36, 0));
        }
    } else {
        pretty(doc, &mut s, 0)?;
    }
    s.push('\n');
    if s.len() > super::MAX || parse(s.as_bytes())?.data != *doc {
        return Err((31, 0));
    }
    Ok(s.into_bytes())
}
