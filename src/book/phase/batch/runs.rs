use super::{Batch, HEAD, MAX_FRAME, R, Value, WIDTH, post, request, sweep};
mod cursor;
mod directory;
pub(in crate::book) use cursor::Tape;
pub use cursor::direct;
pub(in crate::book) use cursor::lower::compile as lower;
pub(in crate::book) use directory::compile as directory;
pub(super) use directory::splice;

pub const OP: u8 = 130;
const REPEAT: u16 = 1 << 15;
const _: () = assert!(REPEAT as usize == super::super::LIMIT);
const _: () = assert!((sweep::MAX_ROWS - 1) * 32768 < i32::MAX as usize);

pub fn seal(frame: &[u8]) -> [u8; 32] {
    post::seal(OP, &[0; 32], frame)
}

pub(in crate::book) fn compile(pin: &Value, input: &Value, cap: &Value) -> R<Value> {
    request(pin, input, cap, true)
}

pub(super) fn quote(
    bytes: &[u8],
    tag: [u8; 32],
    n: usize,
    bounds: [u16; 2],
    cost: [usize; 5],
    limit: u32,
) -> Value {
    super::json!([
        64,
        bytes[0],
        [n, bounds, cost, limit],
        bytes.len(),
        hex::encode(tag),
        hex::encode(bytes),
        false
    ])
}

fn value(row: &[u8]) -> u16 {
    u16::from_le_bytes([row[0], row[1]])
}

pub(super) fn encode(data: &[u8]) -> impl Iterator<Item = u8> + '_ {
    let mut rows = data.as_chunks::<WIDTH>().0;
    std::iter::from_fn(move || {
        let head = rows.first()?;
        let first = value(head);
        let mut code = value(&head[2..]) - 1;
        let mut token = [0u8; 8];
        token[..2].copy_from_slice(&first.to_le_bytes());
        let mut taken = 1;
        if rows.len() >= 3 && head[2..] == rows[1][2..] {
            let delta = i32::from(value(&rows[1])) - i32::from(first);
            let mut len = 2;
            while len < rows.len()
                && rows[len][2..] == head[2..]
                && i32::from(value(&rows[len])) == i32::from(first) + delta * len as i32
            {
                len += 1;
            }
            if len >= 3 {
                code |= REPEAT;
                token[4..6].copy_from_slice(&(delta as i16).to_le_bytes());
                token[6..].copy_from_slice(&(len as u16).to_le_bytes());
                taken = len;
            }
        }
        rows = &rows[taken..];
        token[2..4].copy_from_slice(&code.to_le_bytes());
        Some(token.into_iter().take(if taken > 1 { 8 } else { 4 }))
    })
    .flatten()
}

pub(in crate::book) fn pack(map: &[u8]) -> Option<Vec<u8>> {
    if map.first() != Some(&super::OP) || map.len() < HEAD + 3 * WIDTH {
        return None;
    }
    let mut bytes = Vec::with_capacity(HEAD + 8);
    bytes.extend([OP, 1]);
    bytes.extend_from_slice(&map[2..HEAD]);
    bytes.extend(encode(&map[HEAD..]));
    (bytes.len() < map.len()).then_some(bytes)
}

pub(in crate::book) fn restore(pin: &[u8; 32], body: &[u8], buf: &mut Vec<u8>) -> R<()> {
    if body.len() < 12 || body.len() >= MAX_FRAME - 34 || !body.len().is_multiple_of(4) {
        return Err((27, 0));
    }
    let (limit, encoded) = body.split_at(4);
    buf.clear();
    buf.extend([super::OP, 1]);
    buf.extend(pin);
    buf.extend(limit);
    let mut tokens = encoded.as_chunks::<4>().0.iter();
    let mut total = 0;
    while let Some(row) = tokens.next() {
        let first = value(row);
        let code = value(&row[2..]);
        let width = (code & !REPEAT) + 1;
        let (step, n) = if code & REPEAT == 0 {
            (0, 1)
        } else {
            let more = tokens.next().ok_or((25, total))?;
            let n = usize::from(value(&more[2..]));
            if n < 3 {
                return Err((27, total));
            }
            (i32::from(i16::from_le_bytes([more[0], more[1]])), n)
        };
        if n > sweep::MAX_ROWS - total {
            return Err((4, total));
        }
        let end = i32::from(first) + step * (n - 1) as i32;
        let last = u16::try_from(end).map_err(|_| (27, total))?;
        first.max(last).checked_add(width - 1).ok_or((27, total))?;
        buf.reserve(n * WIDTH);
        for i in 0..n {
            buf.extend(((i32::from(first) + i as i32 * step) as u16).to_le_bytes());
            buf.extend(width.to_le_bytes());
        }
        total += n;
    }
    if total * WIDTH <= encoded.len() || !encode(&buf[HEAD..]).eq(encoded.iter().copied()) {
        return Err((27, total));
    }
    Ok(())
}

pub fn open<'a>(frame: &[u8], grant: &[u8; 32], buf: &'a mut Vec<u8>) -> R<Batch<'a>> {
    if !(HEAD + 8..MAX_FRAME).contains(&frame.len()) || frame[..2] != [OP, 1] {
        return Err((27, 0));
    }
    if seal(frame) != *grant {
        return Err((31, 0));
    }
    restore(frame[2..34].try_into().unwrap(), &frame[34..], buf)?;
    Batch::parse(buf)
}

#[cfg(test)]
mod tests;
