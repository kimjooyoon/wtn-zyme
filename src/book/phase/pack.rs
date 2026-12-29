use super::{HEAD, LIMIT, R, Span, Value, WIDTH, json};

mod stream;
pub(crate) use stream::wire;
pub(crate) const OP: u8 = 123;

struct Packed {
    spans: Vec<Span>,
    positions: usize,
    before: usize,
    visits: usize,
    folded: bool,
}

fn point(id: u16, weight: u16) -> Span {
    Span {
        start: id,
        step: 0,
        len: 1,
        weight,
    }
}

fn parse(row: &Value, i: usize) -> R<Span> {
    if let Some(n) = row.as_u64() {
        return Ok(point(u16::try_from(n).map_err(|_| (27, i))?, 1));
    }
    Span::parse(row, i)
}

impl Packed {
    fn emit(&mut self, mut next: Span, budget: usize) -> bool {
        self.visits += usize::from(next.len);
        if let Some(prev) = self.spans.last_mut()
            && prev.weight == next.weight
        {
            let end = i64::from(prev.start) + i64::from(prev.step) * i64::from(prev.len - 1);
            let delta = i32::from(next.start) - end as i32;
            if delta != 0 && (prev.len == 1 || prev.step == delta) {
                prev.step = delta;
                if next.len == 1 || next.step == delta {
                    prev.len += next.len;
                    return true;
                }
                prev.len += 1;
                next.start = (i32::from(next.start) + next.step) as u16;
                next.len -= 1;
                if next.len == 1 {
                    next.step = 0;
                }
            }
        }
        if self.spans.len() == budget {
            return false;
        }
        self.spans.push(next);
        true
    }

    fn build(rows: &[Value], folded: bool) -> R<Option<Self>> {
        let budget = rows.len().min(512);
        let mut pack = Self {
            spans: Vec::new(),
            positions: 0,
            before: 0,
            visits: 0,
            folded,
        };
        let mut tail: Option<Span> = None;
        for (i, row) in rows.iter().enumerate() {
            let atom = parse(row, i)?;
            let end = atom.end(i)?;
            pack.positions += usize::from(atom.len) * usize::from(atom.weight);
            if pack.positions > LIMIT {
                return Err((4, i));
            }
            pack.before += usize::from(atom.len);
            if !folded {
                if !pack.emit(atom, budget) {
                    return Ok(None);
                }
                continue;
            }
            let mut first = point(atom.start, atom.weight);
            if let Some(t) = tail.take() {
                if t.start == first.start {
                    first.weight += t.weight;
                } else if !pack.emit(t, budget) {
                    return Ok(None);
                }
            }
            if atom.len == 1 {
                tail = Some(first);
                continue;
            }
            if !pack.emit(first, budget) {
                return Ok(None);
            }
            if atom.len > 2 {
                let inner = Span {
                    start: (i32::from(atom.start) + atom.step) as u16,
                    step: if atom.len == 3 { 0 } else { atom.step },
                    len: atom.len - 2,
                    weight: atom.weight,
                };
                if !pack.emit(inner, budget) {
                    return Ok(None);
                }
            }
            tail = Some(point(end, atom.weight));
        }
        if let Some(t) = tail
            && !pack.emit(t, budget)
        {
            return Ok(None);
        }
        Ok(Some(pack))
    }

    fn choose(parts: &Value) -> R<Self> {
        let rows = parts.as_array().ok_or((27, 2))?;
        if !(1..=LIMIT).contains(&rows.len()) {
            return Err((4, 2));
        }
        if let Some(plan) = Self::build(rows, true)? {
            return Ok(plan);
        }
        Self::build(rows, false)?.ok_or((4, 2))
    }
}

pub(super) fn frame(parts: &Value, pin: &[u8; 32], mask: u8) -> R<Vec<u8>> {
    Ok(bytes(Packed::choose(parts)?, pin, mask))
}

pub(super) struct Fold {
    pack: Packed,
    id: u16,
    weight: u16,
}

impl Fold {
    pub(super) fn start(id: u16) -> Self {
        Self {
            pack: Packed {
                spans: Vec::new(),
                positions: 1,
                before: 0,
                visits: 0,
                folded: true,
            },
            id,
            weight: 1,
        }
    }
    pub(super) fn push(&mut self, id: u16) -> bool {
        if self.pack.positions == LIMIT {
            return false;
        }
        self.pack.positions += 1;
        if id == self.id {
            self.weight += 1;
            return true;
        }
        if !self.pack.emit(point(self.id, self.weight), 512) {
            return false;
        }
        self.id = id;
        self.weight = 1;
        true
    }
    fn finish(mut self) -> Option<Packed> {
        if !self.pack.emit(point(self.id, self.weight), 512) {
            return None;
        }
        self.pack.before = self.pack.positions;
        Some(self.pack)
    }
    pub(super) fn compact(self, pin: &[u8; 32], mask: u8) -> Option<Vec<u8>> {
        let packed = self.finish()?;
        (packed.spans.len() * WIDTH <= 2 * packed.positions).then(|| bytes(packed, pin, mask))
    }
}

fn bytes(pack: Packed, pin: &[u8; 32], mask: u8) -> Vec<u8> {
    let mut frame = Vec::with_capacity(HEAD + WIDTH * pack.spans.len());
    frame.extend([super::OP, 1, mask]);
    frame.extend(pin);
    for row in pack.spans {
        row.write(&mut frame);
    }
    frame
}

pub(in crate::book) fn plan(parts: &Value, cap: &Value) -> R<Value> {
    let limit = cap.as_u64().ok_or((27, 3))?;
    view(Packed::choose(parts)?, limit)
}

fn view(pack: Packed, limit: u64) -> R<Value> {
    let rows: Vec<_> = pack
        .spans
        .iter()
        .map(|s| (s.start, s.step, s.len, s.weight))
        .collect();
    let bytes = serde_json::to_vec(&rows).map_err(|_| (13, 2))?.len();
    Ok(json!([
        64,
        OP,
        [
            pack.positions,
            pack.before,
            pack.visits,
            rows.len(),
            pack.folded
        ],
        bytes,
        (bytes as u64 <= limit).then_some(rows),
        false
    ]))
}

#[cfg(test)]
mod tests;
