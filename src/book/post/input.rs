use super::{Event, valid};

fn decimal(word: &str) -> Option<u64> {
    if word.is_empty() || word.len() > 10 || (word.starts_with('0') && word.len() > 1) {
        return None;
    }
    let mut num = 0;
    for x in word.bytes() {
        let digit = x.wrapping_sub(b'0');
        if digit > 9 {
            return None;
        }
        num = num * 10 + digit as u64;
    }
    Some(num)
}
pub fn id(word: &str, head: char) -> Option<u64> {
    decimal(word.strip_prefix(head)?).filter(|n| *n <= 65535)
}

pub fn decode(line: &str) -> Option<Event> {
    if line.len() > 48 {
        return None;
    }
    let mut fields = line.split(' ');
    let kind = fields.next()?;
    let actor = |s: &str| id(s, 'a');
    let claim = |s: &str| id(s, 'c');
    let x = fields.next()?;
    let y = fields.next()?;
    let e = match kind {
        "deposit" => [2, actor(x)?, 0, decimal(y)?],
        "grant" => [3, actor(x)?, 0, decimal(y)?],
        "withdraw" => [4, actor(x)?, 0, decimal(y)?],
        "offer" => [5, actor(y)?, claim(x)?, decimal(fields.next()?)?],
        "cancel" => [6, actor(y)?, claim(x)?, 0],
        "pay" => [7, actor(x)?, actor(y)?, decimal(fields.next()?)?],
        _ => return None,
    };
    (fields.next().is_none() && valid(e)).then_some(e)
}
