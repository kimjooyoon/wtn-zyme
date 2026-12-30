use super::{R, Value, events, json, matrix, phase, post, recovery, snapshot, windows};
use sha2::{Digest, Sha256};
use std::io::{BufRead, Read};

pub mod join;
pub mod pick;
pub mod reconcile;
pub mod resume;
pub mod sequence;
pub const OP: u8 = 120;
pub const WIRE: usize = 120 << 10;
pub const OUTPUT: usize = 4 << 20;
const POSITIONS: usize = 1 << 20;
type Revision = [u8; 32];

pub(in crate::book) fn compile(args: &[Value]) -> R<Value> {
    let (ticket, selectors, picks, limit) = match args {
        [code, key, n, indices, cap] if code == pick::PREFIX => {
            return pick::prefix(key, n, indices, cap);
        }
        [code, ticket, selectors, cap] if code == OP => (ticket, selectors, None, cap),
        [code, ticket, selectors, picks, cap] if code == pick::OP => {
            (ticket, selectors, Some(picks), cap)
        }
        _ => return Err((27, 1)),
    };
    let [family, code, key, plan, flag] = ticket.as_array().ok_or((27, 2))?.as_slice() else {
        return Err((27, 2));
    };
    if family != 64 || code != recovery::OP || flag != false {
        return Err((27, 2));
    }
    let grant = post::revision(key)?;
    recovery::Check::open(plan, &grant)?;
    let entries = plan[2].as_array().ok_or((27, 2))?;
    let list = selectors.as_array().ok_or((27, 3))?;
    let shared = matches!(list.as_slice(),[mask,_] if mask.is_u64());
    if !shared && list.len() != entries.len() {
        return Err((27, 3));
    }
    let cap = limit.as_u64().ok_or((27, args.len()))?;
    let mut bytes = vec![OP, 1];
    bytes.extend((entries.len() as u16).to_le_bytes());
    let mut previous = None;
    let mut last = None;
    for (i, entry) in entries.iter().enumerate() {
        let selector = if shared { selectors } else { &list[i] };
        for v in &entry.as_array().ok_or((27, i))?[..2] {
            bytes.extend((v.as_u64().ok_or((27, i))? as u32).to_le_bytes());
        }
        if previous == Some(selector) && selector[0] != matrix::OP {
            bytes.extend([0, 0]);
        } else {
            let [mask, spans] = selector.as_array().ok_or((27, i))?.as_slice() else {
                return Err((27, i));
            };
            let at = bytes.len();
            if mask == snapshot::OP {
                let map = snapshot::directory(&[0; 32], spans)?;
                resume::snapshot_map(&map, &mut bytes)?;
            } else if mask == matrix::OP {
                let pin = post::revision(&entry[2])?;
                resume::program(
                    matrix::OP,
                    &phase::matrix::directory(&pin, spans)?,
                    &mut bytes,
                )
            } else if mask == windows::PROGRAM {
                resume::program(
                    windows::PROGRAM,
                    &phase::batch::runs::directory(spans)?,
                    &mut bytes,
                );
            } else if mask == windows::OP {
                let map = phase::batch::poststate([0; 32], spans)?;
                resume::compact(&map.frame, &mut bytes);
            } else {
                phase::selector(mask, spans, &mut bytes)?;
            }
            if last
                .as_ref()
                .is_some_and(|r: &std::ops::Range<usize>| bytes[r.clone()] == bytes[at..])
            {
                bytes.truncate(at);
                bytes.extend([0, 0]);
            } else {
                last = Some(at..bytes.len());
            }
            previous = Some(selector);
        }
        if bytes.len() > WIRE {
            return Err((4, i));
        }
    }
    let history = History::open(&bytes, &grant)?;
    if let Some(picks) = picks {
        return pick::finish(&history, &bytes, picks, cap);
    }
    Ok(history.reply(key, &bytes, cap))
}

impl History<'_> {
    fn reply(&self, key: &Value, bytes: &[u8], cap: u64) -> Value {
        let frame = (2 * bytes.len() as u64 <= cap).then(|| hex::encode(bytes));
        json!([
            64,
            OP,
            key,
            [
                self.cuts.len(),
                self.positions,
                self.mask,
                self.bounds,
                bytes.len()
            ],
            frame,
            false
        ])
    }
}

struct Cut<'a> {
    start: u64,
    end: u64,
    map: &'a [u8],
}

pub struct History<'a> {
    cuts: Vec<Cut<'a>>,
    pick: Option<Box<pick::Selection>>,
    expected: Revision,
    mask: u8,
    positions: usize,
    has_windows: bool,
    bounds: [u16; 2],
}

pub trait Projection {
    fn apply(&mut self, at: u64, raw: &str) -> R<()>;
    fn project(&mut self, query: &phase::Plan<'_>) -> R<Vec<u8>>;
    fn snapshot(&mut self, _: &snapshot::View<'_>, _: bool) -> R<Vec<u8>> {
        Err((18, 0))
    }
    fn matrix(&mut self, _: &phase::matrix::Matrix<'_>, _: bool) -> R<Vec<u8>> {
        Err((18, 0))
    }
    fn windows(&mut self, _: &windows::View<'_>, _: bool) -> R<Vec<u8>> {
        Err((18, 0))
    }
    fn skip(&mut self, query: &phase::Plan<'_>) -> R<()> {
        self.project(query).map(drop)
    }
}

impl<'a> History<'a> {
    pub fn open(frame: &'a [u8], expected: &Revision) -> R<Self> {
        let [OP, 1, x, y, body @ ..] = frame else {
            return Err((9, 0));
        };
        let n = usize::from(u16::from_le_bytes([*x, *y]));
        if !(1..=recovery::MAX).contains(&n) || frame.len() > WIRE || body.len() < n * 10 {
            return Err((4, 0));
        }
        let mut bytes = body;
        let mut cuts = Vec::with_capacity(n);
        let mut bounds = [u16::MAX, 0];
        let mut mask = 0;
        let mut budget = resume::Budget::default();
        let mut prior = 0;
        let mut map = &[][..];
        let mut scratch = Vec::new();
        for i in 0..n {
            let (h, tail) = bytes.split_at_checked(10).ok_or((25, i))?;
            let start = u64::from(u32::from_le_bytes(h[..4].try_into().unwrap()));
            let size = u64::from(u32::from_le_bytes(h[4..8].try_into().unwrap()));
            if start < prior
                || start + size > recovery::CAP
                || !(1..=events::MAX_BYTES as u64).contains(&size)
            {
                return Err((4, i));
            }
            let width = resume::width(usize::from(u16::from_le_bytes([h[8], h[9]])), tail)?;
            let (selector, tail) = tail.split_at_checked(width).ok_or((25, i))?;
            bytes = tail;
            if width > 0 {
                if selector == map {
                    return Err((27, i));
                }
                budget.select(selector, &mut scratch)?;
                if resume::alias(map, selector) {
                    return Err((27, i));
                }
                map = selector;
            }
            let (reads, [lo, hi]) = budget.account(i)?;
            bounds[0] = bounds[0].min(lo);
            bounds[1] = bounds[1].max(hi);
            mask |= reads;
            prior = start + size;
            cuts.push(Cut {
                start,
                end: prior,
                map,
            });
        }
        if !bytes.is_empty() {
            return Err((25, n));
        }
        Ok(Self {
            cuts,
            pick: None,
            expected: *expected,
            mask,
            positions: budget.total,
            has_windows: budget.mixed,
            bounds,
        })
    }

    pub fn scope(&self) -> (u8, [u16; 2]) {
        (self.mask, self.bounds)
    }

    pub fn window_positions(&self) -> Option<usize> {
        self.has_windows.then_some(self.positions)
    }

    pub fn collect(
        &self,
        input: impl BufRead,
        size: u64,
        revision: &Revision,
        cap: usize,
        doc: &mut impl Projection,
    ) -> R<Vec<u8>> {
        let mut output = Vec::new();
        self.walk(input, size, revision, cap, doc, &mut output)?;
        Ok(output)
    }

    fn walk<P: Projection>(
        &self,
        input: impl BufRead,
        size: u64,
        revision: &Revision,
        cap: usize,
        doc: &mut P,
        sink: &mut impl reconcile::Sink<P>,
    ) -> R<()> {
        if size > recovery::CAP || !(1..=OUTPUT).contains(&cap) {
            return Err((4, 0));
        }
        let mut stream = Stream {
            input: input.take(size),
            at: 0,
            hash: Sha256::new(),
            line: Vec::new(),
        };
        let mut key = join::Rows::new();
        let mut map = Vec::new();
        let mut used = 0;
        let mut over = false;
        for (i, cut) in self.cuts.iter().enumerate() {
            if size < cut.end {
                return Err((19, i));
            }
            stream.until(cut.start, doc, None)?;
            let pin: Revision = stream.hash.clone().finalize().into();
            let packed = resume::packed(cut.map, &pin)?;
            let (op, size) = if let Some((t, _)) = &packed {
                t.header()
            } else {
                let op = resume::restore(cut.map, &pin, &mut map)?;
                (op, events::directory_code(op, map.len())?)
            };
            let [a, b] = size.to_le_bytes();
            let mut binding = post::Binding::new(op, &pin, &[op, 1, a, b]);
            if let Some((t, _)) = &packed {
                t.feed(&pin, &mut binding);
            } else {
                binding.extend(&map);
            }
            let mut approved = Sha256::new();
            sink.begin(doc, cut.end);
            stream.until(cut.end, doc, Some((&mut binding, &mut approved)))?;
            let seal = binding.finish();
            key.append(
                i,
                &(
                    cut.start,
                    cut.end - cut.start,
                    hex::encode(pin),
                    hex::encode(seal),
                    hex::encode(approved.finalize()),
                ),
            )?;
            if !over {
                let keep = self.pick.as_ref().is_none_or(|s| s.includes(i));
                let result = if op == snapshot::OP {
                    let view = snapshot::View::open(&map, &pin)?;
                    let data = doc.snapshot(&view, keep)?;
                    if !keep {
                        continue;
                    }
                    data
                } else if op == matrix::OP {
                    let revision = stream.hash.clone().finalize().into();
                    let view = phase::matrix::Matrix::embedded(&map, revision)?;
                    let data = doc.matrix(&view, keep)?;
                    if !keep {
                        continue;
                    }
                    data
                } else if matches!(op, windows::OP | windows::PROGRAM) {
                    let view = match packed {
                        Some((_, view)) => view,
                        None => windows::View::open(&map, &pin)?,
                    };
                    let data = doc.windows(&view, keep)?;
                    if !keep {
                        continue;
                    }
                    data
                } else {
                    let query = phase::Plan::embedded(&map, &pin)?;
                    if !keep {
                        doc.skip(&query)?;
                        continue;
                    }
                    doc.project(&query)?
                };
                over = result.len() > cap - used;
                if !over {
                    used += result.len();
                    sink.push(doc, op, &seal, &stream.hash, &result)?;
                }
            }
        }
        stream.until(size, doc, None)?;
        if Revision::from(stream.hash.finalize()) != *revision {
            return Err((19, 0));
        }
        if key.finish() != self.expected {
            return Err((31, 0));
        }
        if over {
            return Err((4, 0));
        }
        Ok(())
    }
}

struct Stream<B> {
    input: B,
    at: u64,
    hash: Sha256,
    line: Vec<u8>,
}

impl<B: BufRead> Stream<B> {
    fn until(
        &mut self,
        end: u64,
        doc: &mut impl Projection,
        mut cut: Option<(&mut post::Binding, &mut Sha256)>,
    ) -> R<()> {
        let mut rows = 0;
        while self.at < end {
            self.line.clear();
            let max = (end - self.at).min(events::MAX_BYTES as u64);
            let n = (&mut self.input)
                .take(max)
                .read_until(b'\n', &mut self.line)
                .map_err(|_| (11, 0))?;
            if self.line.last() != Some(&b'\n') {
                return Err((10, 0));
            }
            if let Some((seal, digest)) = &mut cut {
                rows += 1;
                if rows > events::MAX_ROWS
                    || crate::target::statement_id(&self.line[..n - 1]).is_none()
                {
                    return Err((27, rows));
                }
                digest.update(&self.line);
                seal.extend(&self.line);
            }
            self.hash.update(&self.line);
            doc.apply(
                self.at,
                std::str::from_utf8(&self.line).map_err(|_| (13, 0))?,
            )?;
            self.at += n as u64;
        }
        Ok(())
    }
}
