use super::{Prepared, R, Value, events, json, matrix, post, snapshot, windows};
use sha2::{Digest, Sha256};
use std::io::Read;

pub const OP: u8 = 117;
pub const CAP: u64 = 64 << 20;
pub const MAX: usize = 1024;
pub const WIRE: usize = 1 << 18;
type Revision = [u8; 32];

struct Window {
    start: u64,
    end: u64,
    before: Revision,
    approved: Revision,
}

pub struct Check {
    key: Revision,
    windows: Vec<Window>,
}

pub(super) fn hasher() -> Sha256 {
    Sha256::new().chain_update(b"zyme.event.observation.1\0")
}

fn key(plan: &Value) -> R<Revision> {
    let bytes = serde_json::to_vec(plan).map_err(|_| (13, 0))?;
    if bytes.len() > WIRE {
        return Err((4, 0));
    }
    let mut h = hasher();
    h.update(bytes);
    Ok(h.finalize().into())
}

fn seal(rows: Vec<Value>) -> R<Value> {
    let plan = json!([OP, 1, rows]);
    let expected = key(&plan)?;
    Check::open(&plan, &expected)?;
    Ok(json!([64, OP, hex::encode(expected), plan, false]))
}

impl Prepared {
    pub fn recovery(&self, start: u64, approved: &Revision) -> R<Value> {
        let size = if self.bytes.first() == Some(&snapshot::OP) {
            snapshot::Commit::open_snapshot(&self.bytes, &self.pin, &self.tag, approved)?
                .statements
                .len()
        } else if self.bytes.first() == Some(&matrix::OP) {
            matrix::Commit::open_matrix(&self.bytes, &self.pin, &self.tag, approved)?
                .statements
                .len()
        } else if self.bytes.first() == Some(&windows::PROGRAM) {
            windows::Commit::open_program(&self.bytes, &self.pin, &self.tag, approved)?
                .statements
                .len()
        } else if self.bytes.first() == Some(&windows::OP) {
            super::windows::Commit::open_windows(&self.bytes, &self.pin, &self.tag, approved)?
                .statements
                .len()
        } else {
            events::Batch::open(&self.bytes, &self.pin, &self.tag, approved)?
                .statements
                .len()
        };
        seal(vec![json!([
            start,
            size,
            hex::encode(self.pin),
            hex::encode(self.tag),
            hex::encode(approved)
        ])])
    }
}

pub(in crate::book) fn compile(args: &[Value], bank: &crate::library::Bank) -> R<Value> {
    match args {
        [op, ..] if op == snapshot::PREPARE => snapshot::prepare(args),
        [op, ..] if op == matrix::PREPARE => matrix::prepare(args),
        [op, offset, approved, request, extra @ ..] => {
            let cap = match extra {
                [] if op == OP => None,
                [v] if op == super::history::resume::OP => Some(v.as_u64().ok_or((27, 5))?),
                _ => return Err((27, 2)),
            };
            let parts = request.as_array().ok_or((27, 4))?;
            let [op, mode, .., hex_limit] = parts.as_slice() else {
                return Err((27, 4));
            };
            if op != 64
                || (mode != events::OP
                    && mode != windows::OP
                    && mode != windows::PROGRAM
                    && mode != matrix::OP
                    && mode != snapshot::OP)
                || hex_limit != 0
            {
                return Err((27, 4));
            }
            let start = offset.as_u64().ok_or((27, 2))?;
            let digest = post::revision(approved)?;
            let draft = super::prepare(&parts[1..parts.len() - 1], bank)?;
            match cap {
                None => draft.recovery(start, &digest),
                Some(limit) => draft.resume(start, &digest, limit),
            }
        }
        [op, entries] if op == OP => {
            let mut rows = Vec::new();
            for (i, entry) in entries.as_array().ok_or((27, 2))?.iter().enumerate() {
                let [op, mode, id, plan, flag] = entry.as_array().ok_or((27, i))?.as_slice() else {
                    return Err((27, i));
                };
                if op != 64 || mode != OP || flag != false {
                    return Err((27, i));
                }
                let group = Check::open(plan, &post::revision(id)?)?;
                if rows.len() + group.windows.len() > MAX {
                    return Err((4, i));
                }
                rows.extend(plan[2].as_array().ok_or((27, i))?.iter().cloned());
            }
            seal(rows)
        }
        _ => Err((27, 2)),
    }
}

impl Check {
    pub fn open(plan: &Value, expected: &Revision) -> R<Self> {
        let [op, v, list] = plan.as_array().ok_or((27, 0))?.as_slice() else {
            return Err((27, 0));
        };
        if op != OP || v != 1 {
            return Err((9, 0));
        }
        let list = list
            .as_array()
            .filter(|a| (1..=MAX).contains(&a.len()))
            .ok_or((4, 0))?;
        if key(plan)? != *expected {
            return Err((31, 0));
        }
        let mut windows = Vec::with_capacity(list.len());
        let mut at = 0;
        for (i, row) in list.iter().enumerate() {
            let [offset, width, pin, tag, approved] = row.as_array().ok_or((27, i))?.as_slice()
            else {
                return Err((27, i));
            };
            let start = offset
                .as_u64()
                .filter(|n| *n >= at && *n < CAP)
                .ok_or((25, i))?;
            let len = width
                .as_u64()
                .filter(|n| (1..=events::MAX_BYTES as u64).contains(n))
                .ok_or((4, i))?;
            at = start.checked_add(len).filter(|n| *n <= CAP).ok_or((4, i))?;
            post::revision(tag)?;
            windows.push(Window {
                start,
                end: at,
                before: post::revision(pin)?,
                approved: post::revision(approved)?,
            });
        }
        Ok(Self {
            key: *expected,
            windows,
        })
    }

    pub fn observe(&self, mut input: impl Read, size: u64, version: &Revision) -> R<Value> {
        if size > CAP {
            return Err((4, 0));
        }
        let mut cursor = Cursor::default();
        let mut states = Vec::with_capacity(self.windows.len());
        for w in &self.windows {
            let state = if size == w.start && *version == w.before {
                0
            } else if size < w.end {
                3
            } else {
                cursor.step(&mut input, w.start, None)?;
                let prior = cursor.lf && Revision::from(cursor.hash.clone().finalize()) == w.before;
                let mut batch = Sha256::new();
                cursor.step(&mut input, w.end, Some(&mut batch))?;
                if !prior || !cursor.lf || Revision::from(batch.finalize()) != w.approved {
                    3
                } else if size == w.end {
                    1
                } else {
                    2
                }
            };
            states.push(state);
        }
        if cursor.at == size && Revision::from(cursor.hash.finalize()) != *version {
            return Err((19, 0));
        }
        Ok(
            json!([OP,hex::encode(self.key),states,hex::encode(version),size,cursor.at,
          {"attribution":null,"authority":[],"dispatch":false,"durability":null,"retry":false}]),
        )
    }
}

struct Cursor {
    at: u64,
    hash: Sha256,
    lf: bool,
}
impl Default for Cursor {
    fn default() -> Self {
        Self {
            at: 0,
            hash: Sha256::new(),
            lf: true,
        }
    }
}
impl Cursor {
    fn step(&mut self, r: &mut impl Read, to: u64, mut window: Option<&mut Sha256>) -> R<()> {
        let mut buf = [0u8; 8192];
        while self.at < to {
            let n = (to - self.at).min(buf.len() as u64) as usize;
            r.read_exact(&mut buf[..n]).map_err(|_| (11, 0))?;
            self.hash.update(&buf[..n]);
            if let Some(h) = window.as_deref_mut() {
                h.update(&buf[..n]);
            }
            self.lf = buf[n - 1] == 10;
            self.at += n as u64;
        }
        Ok(())
    }
}
