use std::{collections::BTreeMap, sync::Arc};
use wtn_zyme::readback::{Log, Op, Probe, Reply, SLOTS, Subject};

#[rustfmt::skip]
#[path="review.rs"]
mod review;
include!("notes.rs");
const MAX_SLOTS: usize = 64;
const SLOT: Slot = [1; 32];

#[derive(Default)]
struct Host {
    jobs: u64,
    scheme: u64,
    opening: u64,
    opening_bytes: u64,
    operators: u64,
}

struct Finding {
    first: u64,
    independent: u64,
    disputed: bool,
}

struct Review {
    host: Host,
    findings: BTreeMap<Slot, Finding>,
}

struct Frozen {
    slot: Slot,
    view: review::View,
}

impl Record {
    fn status(
        &self,
        source: &review::Current,
        mark: Option<&Checkpoint>,
    ) -> Option<(u64, u64, usize, u8)> {
        let (id, r, n, state) = self.projection(source, mark)?;
        let code = match state {
            "none" => b'n',
            "open" => b'o',
            "resolved" => b'r',
            _ => unreachable!(),
        };
        Some((id, r, n, code))
    }

    #[rustfmt::skip]
    fn guarded(&self,source:&review::Current,checkpoint:Option<&Checkpoint>)->Option<(u64,u64,usize)>{
        let mark = checkpoint?;
        let history = mark.covered.upgrade()?;
        let (_, seen, _) = self.original.view.observe(source)?;
        if seen != mark.review || !Arc::ptr_eq(&self.links, &history) || history.get(&mark.fix)?.1 != Note::Fix {
            return None;
        }
        Some((mark.fix,seen,history.len()))
    }
}

#[derive(Default)]
pub struct Scan;
pub struct Memo([u8; SLOTS]);
pub struct Masks {
    log: Log,
    marks: [Option<u8>; SLOTS],
}

pub trait Engine: Default {
    fn observed(&self, _probe: Probe) -> Option<u8> {
        None
    }
    fn insert(&mut self, _op: Op, _seen: u64) {}
    fn mark(&mut self, _k: usize, _fix: Option<u64>) {}
    fn cached(&self, _k: usize) -> Option<u8> {
        None
    }
    fn retain(&mut self, _k: usize, _answer: u8) {}
}

impl Engine for Scan {}
impl Default for Memo {
    fn default() -> Self {
        Self([0; SLOTS])
    }
}
impl Engine for Memo {
    fn mark(&mut self, k: usize, _fix: Option<u64>) {
        self.0[k] = 0
    }
    fn cached(&self, k: usize) -> Option<u8> {
        (self.0[k] != 0).then_some(self.0[k])
    }
    fn retain(&mut self, k: usize, answer: u8) {
        self.0[k] = answer;
    }
}
impl Default for Masks {
    fn default() -> Self {
        Self {
            log: Log::default(),
            marks: [None; SLOTS],
        }
    }
}
impl Engine for Masks {
    fn observed(&self, probe: Probe) -> Option<u8> {
        Some(self.log.observe(probe))
    }
    fn insert(&mut self, op: Op, seen: u64) {
        assert_eq!(self.log.note(op, seen), Some(true));
    }
    fn mark(&mut self, k: usize, fix: Option<u64>) {
        self.marks[k] = fix.map(|id| self.log.fix(id).unwrap());
    }
    fn cached(&self, k: usize) -> Option<u8> {
        self.log.status(self.marks[k]?)
    }
}

pub struct Original<E> {
    source: review::Current,
    proof: Arc<Review>,
    handle: review::Handle,
    record: Record,
    marks: [Option<Checkpoint>; SLOTS],
    extra: E,
}

impl<E: Engine> Original<E> {
    pub fn new() -> Self {
        let source = review::Current::default();
        let proof = Arc::new(Review {
            host: Host::default(),
            findings: BTreeMap::from([(
                SLOT,
                Finding {
                    first: 1,
                    independent: 2,
                    disputed: false,
                },
            )]),
        });
        let handle = source.admit(SLOT, proof.clone()).unwrap();
        let view = {
            let approved = source.read(SLOT, &handle).unwrap();
            assert!(std::ptr::eq(approved.evidence(), proof.as_ref()));
            approved.view()
        };
        view.bind_history(&source).unwrap();
        let record = Record {
            original: Frozen { slot: SLOT, view },
            links: Arc::default(),
        };
        Self {
            source,
            proof,
            handle,
            record,
            marks: std::array::from_fn(|_| None),
            extra: E::default(),
        }
    }

    fn revision(&self) -> u64 {
        self.record.original.view.observe(&self.source).unwrap().1
    }

    fn project(&mut self, k: usize) -> Option<Reply> {
        let mark = self.marks.get(k)?.as_ref();
        let (id, revision, n, code) = if let Some(code) = self.extra.cached(k) {
            let (id, r, n) = self.record.guarded(&self.source, mark)?;
            (id, r, n, code)
        } else {
            let (id, r, n, code) = self.record.status(&self.source, mark)?;
            self.extra.retain(k, code);
            (id, r, n, code)
        };
        Some(Reply {
            code,
            revision,
            links: n as u8,
            fix: Some(id),
        })
    }

    fn observe(&self, probe: Probe) -> u8 {
        if !probe.valid() {
            return b'x';
        }
        if self.record.original.view.observe(&self.source).is_none() {
            return b'?';
        }
        if let Some(code) = self.extra.observed(probe) {
            return code;
        }
        Self::lookup(&self.record.links, probe)
    }

    fn lookup(links: &Links, probe: Probe) -> u8 {
        let Some(&(parent, note, revision)) = links.get(&probe.id) else {
            return b'?';
        };
        let same = match probe.subject {
            Subject::Fix(p) => (parent, note) == (p, Note::Fix),
            Subject::Retest(p) => (parent, note) == (p, Note::Retest),
            Subject::Dispute(p) => (parent, note) == (p, Note::Dispute),
            Subject::Resolution(f, o) => {
                (parent, note) == (o, Note::Resolution)
                    && matches!(links.get(&o), Some(&(id, Note::Dispute, _)) if id == f)
            }
        };
        if same && revision == probe.review {
            b'e'
        } else {
            b'c'
        }
    }

    pub fn step(&mut self, op: Op) -> Reply {
        let code = match op {
            Op::Observe(probe) => self.observe(probe),
            Op::Read(k) => {
                if let Some(r) = self.project(k as usize) {
                    return r;
                } else {
                    b'?'
                }
            }
            Op::Mark(k, _) if usize::from(k) >= SLOTS => b'x',
            Op::Mark(k, fix) => {
                let mark = self.record.checkpoint(&self.source, fix);
                let k = k as usize;
                let ok = mark.is_some();
                self.extra.mark(k, mark.as_ref().map(|m| m.fix));
                self.marks[k] = mark;
                if ok { b'@' } else { b'x' }
            }
            Op::Reopen(r) | Op::Confirm(r) => {
                let h = if r != self.revision() {
                    None
                } else if matches!(op, Op::Reopen(_)) {
                    self.source.reopen(SLOT, &self.handle)
                } else {
                    self.source.confirm(SLOT, &self.handle, self.proof.clone())
                };
                if let Some(h) = h {
                    self.handle = h;
                    b'v'
                } else {
                    b'x'
                }
            }
            _ => {
                let result = match op {
                    Op::Fix(id, p) => self.record.note(&self.source, SLOT, id, p, Note::Fix),
                    Op::Retest(id, p) => self.record.note(&self.source, SLOT, id, p, Note::Retest),
                    Op::Dispute(id, p) => {
                        self.record.note(&self.source, SLOT, id, p, Note::Dispute)
                    }
                    Op::Resolve(id, f, o, r) if r == self.revision() => {
                        self.record.resolve(&self.source, &self.handle, id, f, o)
                    }
                    _ => None,
                };
                match result {
                    Some(true) => b'+',
                    Some(false) => b'=',
                    None => b'x',
                }
            }
        };
        let revision = self.revision();
        if code == b'+' {
            self.extra.insert(op, revision);
        }
        Reply {
            code,
            revision,
            links: self.record.links.len() as u8,
            fix: None,
        }
    }
}

impl Original<Scan> {
    fn window(&self, ops: &[Op], out: &mut [Reply]) -> Option<()> {
        let guard = self.source.read(SLOT, &self.handle)?;
        let view = guard.view();
        let (_, revision) = view.binding();
        if !self.record.original.view.same_book(&view)
            || revision < self.record.original.view.binding().1
        {
            return None;
        }
        match ops[0] {
            Op::Observe(_) => {
                for (&op, r) in ops.iter().zip(out) {
                    let Op::Observe(probe) = op else { return None };
                    *r = Reply {
                        code: if probe.valid() {
                            Self::lookup(&self.record.links, probe)
                        } else {
                            b'x'
                        },
                        revision,
                        links: self.record.links.len() as u8,
                        fix: None,
                    };
                }
            }
            Op::Read(k) => {
                let mark = self.marks.get(k as usize)?.as_ref();
                let (id, seen, n, code) = self.record.status(&self.source, mark)?;
                if seen != revision {
                    return None;
                }
                out.fill(Reply {
                    code,
                    revision,
                    links: n as u8,
                    fix: Some(id),
                });
            }
            _ => return None,
        }
        drop(guard);
        Some(())
    }

    pub fn batch(&mut self, ops: &[Op], mut out: &mut [Reply]) {
        assert_eq!(ops.len(), out.len());
        for segment in wtn_zyme::readback::windows(ops) {
            let (dst, rest) = out.split_at_mut(segment.len());
            out = rest;
            if segment.len() > 1 && self.window(segment, dst).is_some() {
                continue;
            }
            for (&op, r) in segment.iter().zip(dst) {
                *r = self.step(op);
            }
        }
    }
}
