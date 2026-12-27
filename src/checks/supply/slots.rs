use serde_json::Value;
use std::collections::BTreeMap;

pub const MAX: usize = 256;
pub const WIDTH: usize = 100;
pub const SHARE: usize = 4;
pub const FRAME: usize = 512;

pub fn expand(pair: &Value, code: &Value) -> Option<String> {
    let [needs, deals] = pair.as_array()?.as_slice() else {
        return None;
    };
    for revision in [needs, deals] {
        let id = revision.as_str()?;
        if id.len() != 64
            || !id
                .bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
        {
            return None;
        }
    }
    let [prefix, base, step, span, count] = code.as_array()?.as_slice() else {
        return None;
    };
    let prefix = prefix.as_str()?;
    let base = u32::try_from(base.as_u64()?).ok()?;
    let step = u16::try_from(step.as_u64()?).ok()?;
    let span = u32::try_from(span.as_u64()?).ok()?;
    let count = usize::try_from(count.as_u64()?).ok()?;
    if !valid(prefix) || !(1..=65536).contains(&span) || !(1..=MAX).contains(&count) {
        return None;
    }
    let mut text = String::with_capacity((prefix.len() + 4) * count);
    for i in 0..count {
        if i != 0 {
            text.push('\n');
        }
        let n = base.checked_add((i as u32 * u32::from(step)) % span)?;
        let start = text.len();
        text.push_str(prefix);
        text.push_str(&n.to_string());
        if text.len() - start > WIDTH {
            return None;
        }
    }
    Some(text)
}

fn valid(name: &str) -> bool {
    !name.is_empty()
        && name != "-"
        && name.len() <= WIDTH
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.'))
}

pub struct Slots {
    pub first: Vec<u8>,
    pub order: Vec<u8>,
    pub uses: Vec<u16>,
}

pub fn compile<'a>(names: impl Iterator<Item = &'a str>) -> Result<Slots, usize> {
    let mut slots = BTreeMap::new();
    let mut first = Vec::new();
    let mut order = Vec::new();
    let mut uses = Vec::new();
    for (i, name) in names.enumerate() {
        if i >= MAX || !valid(name) {
            return Err(i);
        }
        let slot = *slots.entry(name).or_insert_with(|| {
            let index = first.len() as u8;
            first.push(i as u8);
            uses.push(0);
            index
        });
        order.push(slot);
        uses[slot as usize] += 1;
    }
    if order.is_empty() {
        return Err(0);
    }
    Ok(Slots { first, order, uses })
}
