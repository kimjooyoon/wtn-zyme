use super::{Plan, R, Value, encode, json, post, seal};

const OPEN: &[u8] = b"{\"codes\":\"";

pub(in crate::book) fn inspect(rev: &Value, mask: &Value, spans: &Value) -> R<Value> {
    let pin = post::revision(rev)?;
    let frame = encode(&pin, mask, spans)?;
    layout(&pin, &frame)
}

pub(super) fn layout(pin: &[u8; 32], frame: &[u8]) -> R<Value> {
    let plan = Plan::embedded(frame, pin)?;
    Ok(json!([
        64,
        115,
        hex::encode(seal(frame)),
        frame[2],
        plan.shape(),
        plan.layout(),
        false
    ]))
}

pub(super) const LABELS: usize = 12;

#[derive(Default)]
pub(super) struct Labels<'a> {
    names: [Option<&'a str>; LABELS],
    totals: [usize; LABELS],
    used: usize,
}
impl<'a> Labels<'a> {
    pub(super) fn push(&mut self, word: Option<&'a str>, n: usize) -> R<u8> {
        let i = match self.names[..self.used]
            .iter()
            .position(|&name| name == word)
        {
            Some(i) => i,
            None if self.used < self.names.len() => {
                let i = self.used;
                self.names[i] = word;
                self.used += 1;
                i
            }
            _ => return Err((31, 0)),
        };
        self.totals[i] += n;
        Ok(b'A' + i as u8)
    }

    pub(super) fn subtract(&mut self, index: usize) -> R<()> {
        let n = self.totals.get_mut(index).ok_or((31, index))?;
        *n = n.checked_sub(1).ok_or((31, index))?;
        Ok(())
    }

    fn counts(&self, out: &mut Vec<u8>, day: u64) -> R<()> {
        self.ordered(out, day, &mut Default::default())
    }

    pub(super) fn ordered(
        &self,
        out: &mut Vec<u8>,
        day: u64,
        cache: &mut (usize, [usize; LABELS]),
    ) -> R<()> {
        let name = |i: usize| self.names[i].unwrap_or("missing");
        if cache.0 != self.used {
            cache.0 = self.used;
            cache.1 = std::array::from_fn(|i| i);
            cache.1[..self.used].sort_unstable_by_key(|&i| (name(i), i));
        }
        let order = &cache.1[..self.used];
        out.extend(b"{\"counts\":{");
        for (i, &key) in order.iter().enumerate() {
            if self.totals[key] == 0 || order.get(i + 1).is_some_and(|&k| name(k) == name(key)) {
                continue;
            }
            if out.last() != Some(&b'{') {
                out.push(b',');
            }
            serde_json::to_writer(&mut *out, name(key)).map_err(|_| (11, 0))?;
            out.push(b':');
            serde_json::to_writer(&mut *out, &self.totals[key]).map_err(|_| (11, 0))?;
        }
        out.extend(b"},\"day\":");
        serde_json::to_writer(&mut *out, &day).map_err(|_| (11, 0))?;
        out.extend(b"}\n");
        Ok(())
    }

    fn finish(&self, out: &mut Vec<u8>, day: u64, ends: &[u16]) -> R<()> {
        out.extend(b"\",\"day\":");
        serde_json::to_writer(&mut *out, &day).map_err(|_| (11, 0))?;
        if !ends.is_empty() {
            out.extend(b",\"ends\":");
            serde_json::to_writer(&mut *out, ends).map_err(|_| (11, 0))?;
        }
        out.extend(b",\"legend\":{");
        for (i, name) in self.names[..self.used].iter().enumerate() {
            if i != 0 {
                out.push(b',');
            }
            out.extend([b'"', b'A' + i as u8, b'"', b':']);
            serde_json::to_writer(&mut *out, name).map_err(|_| (11, 0))?;
        }
        out.extend(b"}}\n");
        Ok(())
    }
}

pub(super) fn counts(missing: usize, offered: usize, cancelled: usize) -> R<Vec<u8>> {
    let mut out = Vec::with_capacity(80);
    append_counts(&mut out, missing, offered, cancelled)?;
    Ok(out)
}

pub(super) fn append_counts(
    out: &mut Vec<u8>,
    missing: usize,
    offered: usize,
    cancelled: usize,
) -> R<()> {
    let mut table = Labels::default();
    for (name, n) in [
        (None, missing),
        (Some("offered"), offered),
        (Some("cancelled"), cancelled),
    ] {
        if n != 0 {
            table.push(name, n)?;
        }
    }
    table.counts(out, 0)
}

struct Runs {
    limit: usize,
    expanded: bool,
    ends: Vec<u16>,
    last: u8,
    seen: usize,
}

impl Runs {
    fn push(&mut self, out: &mut Vec<u8>, code: u8, n: usize, total: usize) {
        if self.limit != 0 {
            if self.last != code {
                if self.ends.len() == self.limit {
                    if !self.expanded {
                        let start = OPEN.len();
                        out.reserve_exact(total + 64 - self.ends.len());
                        out.resize(start + self.seen, 0);
                        let mut end = self.seen;
                        for i in (0..self.ends.len()).rev() {
                            let begin = if i == 0 { 0 } else { self.ends[i - 1] as usize };
                            let prior = out[start + i];
                            out[start + begin..start + end].fill(prior);
                            end = begin;
                        }
                        self.expanded = true;
                    }
                    self.ends = Vec::new();
                    self.limit = 0;
                } else {
                    if !self.expanded {
                        out.push(code);
                    }
                    self.ends.push((self.seen + n) as u16);
                    self.last = code;
                }
            } else if let Some(end) = self.ends.last_mut() {
                *end += n as u16;
            }
        }
        if self.expanded {
            out.resize(out.len() + n, code);
        }
        self.seen += n;
    }
}

impl Plan<'_> {
    pub fn layout(&self) -> [usize; 3] {
        plan_layout(self.frame[2], self.shape())
    }
    pub fn render<'a>(&self, day: u64, read: impl FnMut(u16) -> Option<&'a str>) -> R<Vec<u8>> {
        emit(self.frame[2], self.shape(), self.segments(), day, read)
    }
}
fn plan_layout(mask: u8, [positions, visits]: [usize; 2]) -> [usize; 3] {
    if mask & 6 == 0 {
        return [0, 0, 0];
    }
    let max = if mask & 4 == 0 {
        0
    } else {
        positions.saturating_sub(11) / 7
    };
    let mode = if max == 0 {
        1
    } else if visits <= max {
        2
    } else {
        3
    };
    [
        mode,
        max.min(visits),
        usize::from(mask & 2 != 0 || max == 0) * positions,
    ]
}

pub(super) fn emit<'a>(
    mask: u8,
    shape: [usize; 2],
    segments: impl Iterator<Item = (u16, usize)>,
    day: u64,
    mut read: impl FnMut(u16) -> Option<&'a str>,
) -> R<Vec<u8>> {
    let [mode, limit, dense] = plan_layout(mask, shape);
    let mut table = Labels::default();
    let mut out = Vec::with_capacity(dense + if dense > 128 { 144 } else { 64 });
    let mut runs = Runs {
        limit,
        expanded: dense != 0,
        ends: Vec::new(),
        last: 0,
        seen: 0,
    };
    if mode != 0 {
        out.extend(OPEN);
    }
    for (id, n) in segments {
        let byte = table.push(read(id), n)?;
        if mode != 0 {
            runs.push(&mut out, byte, n, shape[0]);
        }
    }
    if mode != 0 {
        if runs.ends.is_empty() {
            table.finish(&mut out, day, &[])?;
            if mask & 6 == 6 {
                out.extend_from_within(..);
            }
        } else {
            if runs.expanded {
                table.finish(&mut out, day, &[])?;
                out.extend(OPEN);
                let mut from = OPEN.len();
                for &end in &runs.ends {
                    out.push(out[from]);
                    from = OPEN.len() + usize::from(end);
                }
            }
            table.finish(&mut out, day, &runs.ends)?;
        }
    }
    if mask & 1 != 0 {
        let before = out.len();
        table.counts(&mut out, day)?;
        out.rotate_left(before);
    }
    out.shrink_to_fit();
    Ok(out)
}
