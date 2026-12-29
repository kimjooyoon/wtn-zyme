use super::{History, R, Revision, Value, WIRE, events, json, post, recovery, resume, snapshot};
use sha2::{Digest, Sha256};
use std::io::{BufRead, Read, Write};

pub const OP: u8 = 146;
pub const META: usize = 1024;

pub(super) struct Rows {
    hash: Sha256,
    row: Vec<u8>,
}

impl Rows {
    pub(super) fn new() -> Self {
        Self {
            hash: recovery::hasher().chain_update(b"[117,1,["),
            row: Vec::new(),
        }
    }
    pub(super) fn append(&mut self, i: usize, row: &impl serde::Serialize) -> R<()> {
        self.row.clear();
        if i != 0 {
            self.row.push(b',')
        }
        serde_json::to_writer(&mut self.row, row).map_err(|_| (13, i))?;
        self.hash.update(&self.row);
        Ok(())
    }
    pub(super) fn finish(self) -> Revision {
        self.hash.chain_update(b"]]").finalize().into()
    }
}

struct Item<'a> {
    extra: Option<&'a Value>,
    ticket: &'a Value,
    read: &'a Value,
    positions: &'a Value,
    size: usize,
}
impl<'a> Item<'a> {
    fn parse(value: &'a Value, i: usize) -> R<Self> {
        let (extra, inner) = match value.as_array().ok_or((27, i))?.as_slice() {
            [a, b, h, r, Value::Bool(false)] if a == 64 && b == snapshot::PREPARE => (Some(h), r),
            _ => (None, value),
        };
        let [a, b, ticket, read, positions, Value::Bool(false)] =
            inner.as_array().ok_or((27, i))?.as_slice()
        else {
            return Err((27, i));
        };
        if a != 64
            || b != resume::OP
            || !matches!(ticket.as_array().map(Vec::as_slice),Some([x,y,_,_,Value::Bool(false)]) if x==64&&y==recovery::OP)
        {
            return Err((27, i));
        }
        let size = read[3][4]
            .as_u64()
            .filter(|n| (14..=WIRE as u64).contains(n))
            .ok_or((4, i))? as usize;
        Ok(Self {
            extra,
            ticket,
            read,
            positions,
            size,
        })
    }
    fn validate(&self, raw: &[u8], i: usize) -> R<&'a Value> {
        let key = &self.ticket[2];
        let pin = post::revision(key)?;
        let plan = &self.ticket[3];
        let [entry] = plan[2].as_array().ok_or((27, i))?.as_slice() else {
            return Err((27, i));
        };
        recovery::Check::open(plan, &pin)?;
        if !raw.starts_with(&[super::OP, 1, 1, 0]) {
            return Err((27, i));
        }
        let part = History::open(raw, &pin)?;
        let [cut] = part.cuts.as_slice() else {
            return Err((27, i));
        };
        let summary = part.reply(key, raw, 0);
        let fields = self
            .read
            .as_array()
            .filter(|a| a.len() == 6)
            .ok_or((27, i))?;
        if raw.len() != self.size
            || entry[0] != cut.start
            || entry[1] != cut.end - cut.start
            || self.positions != &json!(part.window_positions())
            || fields[..4] != summary.as_array().unwrap()[..4]
            || fields[5] != false
        {
            return Err((31, i));
        }
        if let Some(h) = self.extra {
            let mut map = Vec::new();
            let revision = post::revision(&entry[2])?;
            if resume::restore(cut.map, &revision, &mut map)? != snapshot::OP {
                return Err((31, i));
            }
            let view = snapshot::View::open(&map, &revision)?;
            let [lo, hi] = view.bounds();
            let rows = h[2][0]
                .as_u64()
                .filter(|v| (1..=events::MAX_ROWS as u64).contains(v))
                .ok_or((27, i))?;
            let verbs = h[2][1]
                .as_u64()
                .filter(|v| (1..1 << 19).contains(v))
                .ok_or((27, i))?;
            if verbs.count_ones() as u64 > rows
                || rows > cut.end - cut.start
                || h != &json!([
                    64,
                    [snapshot::OP, 3, entry[2], entry[3]],
                    [
                        rows,
                        verbs,
                        view.reads(),
                        view.visits(),
                        4 + map.len() + (cut.end - cut.start) as usize,
                        [map[0], view.mask(), lo, hi, view.view_bound()]
                    ],
                    null,
                    false
                ])
            {
                return Err((31, i));
            }
        }
        Ok(entry)
    }
}

struct Builder {
    data: Vec<u8>,
    last: std::ops::Range<usize>,
    key: Rows,
}
impl Builder {
    fn new(n: usize) -> R<Self> {
        if !(1..=recovery::MAX).contains(&n) {
            return Err((4, 0));
        }
        let [a, b] = (n as u16).to_le_bytes();
        Ok(Self {
            data: vec![super::OP, 1, a, b],
            last: 0..0,
            key: Rows::new(),
        })
    }

    fn append(&mut self, i: usize, item: Item<'_>, raw: &[u8]) -> R<()> {
        let entry = item.validate(raw, i)?;
        self.key.append(i, entry)?;
        let map = &raw[12..];
        let previous = &self.data[self.last.clone()];
        let same =
            !previous.is_empty() && (map == previous || resume::alias(&previous[2..], &map[2..]));
        let n = if same { 2 } else { map.len() };
        if self.data.len() + 8 + n > WIRE {
            return Err((4, i));
        }
        self.data.extend_from_slice(&raw[4..12]);
        if same {
            self.data.extend([0, 0]);
        } else {
            let pos = self.data.len();
            self.data.extend_from_slice(map);
            self.last = pos..pos + n;
        }
        Ok(())
    }

    fn finish(self) -> R<Program> {
        let key = self.key.finish();
        History::open(&self.data, &key)?;
        Ok(Program {
            data: self.data,
            key,
        })
    }
}

pub struct Program {
    data: Vec<u8>,
    key: Revision,
}
impl Program {
    pub fn read(n: usize, mut input: impl BufRead) -> R<Self> {
        let mut plan = Builder::new(n)?;
        let mut line = Vec::new();
        let mut raw = Vec::new();
        for i in 0..n {
            line.clear();
            input
                .by_ref()
                .take(META as u64 + 1)
                .read_until(10, &mut line)
                .map_err(|_| (11, i))?;
            let text = line.strip_suffix(b"\n").ok_or((25, i))?;
            let value: Value = serde_json::from_slice(text).map_err(|_| (13, i))?;
            let row = Item::parse(&value, i)?;
            if !row.read[4].is_null() {
                return Err((27, i));
            }
            raw.resize(row.size, 0);
            input.read_exact(&mut raw).map_err(|e| {
                if e.kind() == std::io::ErrorKind::UnexpectedEof {
                    (25, i)
                } else {
                    (11, i)
                }
            })?;
            plan.append(i, row, &raw)?;
        }
        if !input.fill_buf().map_err(|_| (11, n))?.is_empty() {
            return Err((25, n));
        }
        plan.finish()
    }
    pub fn quote(&self, cap: u64) -> R<Value> {
        let hist = History::open(&self.data, &self.key)?;
        let summary = hist.reply(&json!(hex::encode(self.key)), &self.data, cap);
        Ok(json!([64, OP, summary, hist.window_positions(), false]))
    }
    pub fn release(self, expected: &Revision, limit: usize) -> R<Vec<u8>> {
        if &self.key != expected {
            return Err((31, 0));
        }
        if self.data.len() > limit {
            return Err((4, self.data.len()));
        }
        Ok(self.data)
    }
}

pub(in crate::book) fn compile(args: &[Value]) -> R<Value> {
    let [_, Value::Array(rows), cap] = args else {
        return Err((27, 1));
    };
    let cap = cap.as_u64().ok_or((27, 3))?;
    let mut builder = Builder::new(rows.len())?;
    let mut raw = Vec::new();
    for (i, q) in rows.iter().enumerate() {
        let item = Item::parse(q, i)?;
        let hex = item.read[4]
            .as_str()
            .filter(|s| s.len() == 2 * item.size && post::lower_hex(s))
            .ok_or((27, i))?;
        raw.resize(item.size, 0);
        hex::decode_to_slice(hex, &mut raw).map_err(|_| (27, i))?;
        builder.append(i, item, &raw)?;
    }
    builder.finish()?.quote(cap)
}

pub(crate) fn template() -> Value {
    json!(["history_join",["saved_recoveries","hex_B"],
    [1,2,[[64,OP,{"1":[0]},{"1":[1]}]],[{"0":[0]}]]])
}

pub fn count(n: &str) -> R<usize> {
    n.parse::<usize>()
        .ok()
        .filter(|v| (1..=recovery::MAX).contains(v) && v.to_string() == n)
        .ok_or((4, 0))
}

pub fn native(words: &[String], input: impl BufRead, mut out: impl Write) -> R<()> {
    match words {
        [n] => {
            let p = Program::read(count(n)?, input)?;
            writeln!(out, "{}", p.quote(0)?).map_err(|_| (11, 0))
        }
        [n, tag, cap] => {
            let grant = post::revision(&json!(tag))?;
            let limit = cap
                .parse::<usize>()
                .ok()
                .filter(|v| v.to_string() == *cap)
                .ok_or((27, 3))?;
            let p = Program::read(count(n)?, input)?;
            out.write_all(&p.release(&grant, limit)?)
                .map_err(|_| (11, 0))
        }
        _ => Err((27, 2)),
    }
}
