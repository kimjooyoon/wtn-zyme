use crate::kernel::projector::project;
use crate::{R, Value, json, tranche::Step};
mod log;
pub use log::Log;

pub(crate) const STEPS: &[Step] = &[
    Step {
        id: 2400,
        key: "reward.receipt_program",
        name: "receipt_ir",
        fields: &["1 ops 2 replies 3 select 4 observe 5 credit"],
        tags: "receipt_ir wtn-credit annotation readback dispute fix resolution synthetic program",
        out: "one record, simulation only, no signing or settlement",
        after: None,
    },
    Step {
        id: 2401,
        key: "reward.receipt_log",
        name: "receipt_log",
        fields: &["1..256 receipt_ir ops on one synthetic record"],
        tags: "receipt_log wtn-credit readback award correction dispute resolution revision checkpoint history stale status observe duplicate lost acknowledgement conflict",
        out: "ordered codes and last projection if final op reads a valid mark, no settlement",
        after: Some(2400),
    },
];

pub const LIMIT: usize = 256;
pub const SLOTS: usize = 64;
pub const REFERENCE: &str = "d4c2684c27a299b9b949efef13f4a07cfe0a5c04";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Subject {
    Fix(u64),
    Retest(u64),
    Dispute(u64),
    Resolution(u64, u64),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Probe {
    pub id: u64,
    pub subject: Subject,
    pub review: u64,
}

impl Probe {
    pub fn valid(self) -> bool {
        self.id != 0
            && self.review != 0
            && !matches!(
                self.subject,
                Subject::Resolution(0, _) | Subject::Resolution(_, 0)
            )
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    Fix(u64, u64),
    Retest(u64, u64),
    Dispute(u64, u64),
    Resolve(u64, u64, u64, u64),
    Reopen(u64),
    Confirm(u64),
    Mark(u8, u64),
    Read(u8),
    Observe(Probe),
}

pub fn parse(rows: &Value) -> R<Vec<Op>> {
    let items = rows.as_array().ok_or((27, 0))?;
    if !(1..=LIMIT).contains(&items.len()) {
        return Err((4, items.len()));
    }
    let mut ops = Vec::with_capacity(items.len());
    for (i, row) in items.iter().enumerate() {
        let mut words = [0; 6];
        let fields = row
            .as_array()
            .filter(|r| r.len() <= words.len())
            .ok_or((27, i))?;
        for (dst, value) in words.iter_mut().zip(fields) {
            *dst = value.as_u64().ok_or((27, i))?;
        }
        ops.push(match words[..fields.len()] {
            [0, id, parent] => Op::Fix(id, parent),
            [1, id, parent] => Op::Retest(id, parent),
            [2, id, fix] => Op::Dispute(id, fix),
            [3, id, fix, objection, seen] => Op::Resolve(id, fix, objection, seen),
            [4, seen] => Op::Reopen(seen),
            [5, seen] => Op::Confirm(seen),
            [6, k, fix] if k < 64 => Op::Mark(k as u8, fix),
            [7, k] if k < 64 => Op::Read(k as u8),
            [8, ref args @ ..] => {
                let (id, subject, review) = match *args {
                    [0, id, p, r] => (id, Subject::Fix(p), r),
                    [1, id, p, r] => (id, Subject::Retest(p), r),
                    [2, id, p, r] => (id, Subject::Dispute(p), r),
                    [3, id, f, o, r] => (id, Subject::Resolution(f, o), r),
                    _ => return Err((27, i)),
                };
                let probe = Probe {
                    id,
                    subject,
                    review,
                };
                if !probe.valid() {
                    return Err((27, i));
                }
                Op::Observe(probe)
            }
            _ => return Err((27, i)),
        });
    }
    Ok(ops)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Reply {
    pub code: u8,
    pub revision: u64,
    pub links: u8,
    pub fix: Option<u64>,
}

pub fn windows(ops: &[Op]) -> impl Iterator<Item = &[Op]> {
    ops.chunk_by(|left, right| match (left, right) {
        (Op::Observe(_), Op::Observe(_)) => true,
        (Op::Read(a), Op::Read(b)) => a == b,
        _ => false,
    })
}

pub struct Session {
    log: Log,
    revision: u64,
    marks: [Option<u8>; SLOTS],
}

impl Default for Session {
    fn default() -> Self {
        Self {
            log: Log::default(),
            revision: 1,
            marks: [None; SLOTS],
        }
    }
}

impl Session {
    pub fn batch(&mut self, ops: &[Op]) -> R<Vec<Reply>> {
        if !(1..=LIMIT).contains(&ops.len()) {
            return Err((4, ops.len()));
        }
        let mut replies = Vec::with_capacity(ops.len());
        for window in windows(ops) {
            if let Op::Read(_) = window[0] {
                replies.resize(replies.len() + window.len(), self.step(window[0]));
            } else {
                replies.extend(window.iter().map(|&op| self.step(op)));
            }
        }
        Ok(replies)
    }

    pub fn step(&mut self, op: Op) -> Reply {
        let mut fix = None;
        let code = match op {
            Op::Observe(probe) => self.log.observe(probe),
            Op::Reopen(r) | Op::Confirm(r) => {
                let action = if matches!(op, Op::Reopen(_)) { 1 } else { 2 };
                let next = project([action, 1, 1, self.revision, 1, 1, r]);
                if next != 0 {
                    self.revision = next;
                    self.marks.fill(None);
                    b'v'
                } else {
                    b'x'
                }
            }
            Op::Mark(k, id) => {
                if let Some(dst) = self.marks.get_mut(usize::from(k)) {
                    *dst = self.log.fix(id);
                    if dst.is_some() { b'@' } else { b'x' }
                } else {
                    b'x'
                }
            }
            Op::Read(k) => match self.marks.get(usize::from(k)).copied().flatten() {
                None => b'?',
                Some(i) => {
                    let (id, status) = self.log.project(i);
                    fix = Some(id);
                    status
                }
            },
            _ => match self.log.note(op, self.revision) {
                Some(true) => {
                    self.marks.fill(None);
                    b'+'
                }
                Some(false) => b'=',
                None => b'x',
            },
        };
        Reply {
            code,
            revision: self.revision,
            links: self.log.count(),
            fix,
        }
    }
}

pub fn render(rows: &[Reply]) -> R<Value> {
    let last = rows.last().ok_or((4, 0))?;
    let codes = String::from_utf8(rows.iter().map(|r| r.code).collect()).map_err(|_| (31, 0))?;
    Ok(
        json!({"codes":codes,"last":[last.fix,last.revision,last.links],
        "sim":true,"current":null,"verified":false,"retry":false,"balance_delta":0}),
    )
}

pub(crate) fn run(op: &str, args: &[&Value]) -> R<Value> {
    match (op, args) {
        ("receipt_ir", [v]) => match v.as_u64() {
            Some(1) => Ok(json!({"task":"receipt_log","initial_review":1,"ops":[
                "0 fix id parent","1 retest id parent","2 dispute id fix","3 resolve id fix dispute review",
                "4 reopen review","5 confirm review","6 mark k fix","7 read k","8 see receipt_ir 4"],
                "id":"u64 >0, parent 0 original","k":"0..63","replies":["receipt_ir",2]})),
            Some(2) => Ok(
                json!({"codes":"x refused = duplicate + appended v revision @ marked ? unknown n none o open r resolved e exact c id conflict",
                "last":["fix if read","review","links"],"invalidate":"append or revision","links":64,"steps":LIMIT,
                "verified":false,"authority":[],"select":["receipt_ir",3]}),
            ),
            Some(3) => Ok(json!({"argv":["sh","ci/blood/check.sh","receipt"],
                "stdin":["receipt_log","ops"],"wtn":REFERENCE,
                "proof":"proof/readback/Status.lean","use":"catalog","scope":"one synthetic award","retry":false})),
            Some(4) => Ok(
                json!({"task":"receipt_log","observe":["8 0|1|2 id parent original_review","8 3 id fix dispute original_review"],
                "codes":"e exact c id conflict ? unseen","scope":"supplied prefix only","review":">0 at append",
                "example":[[0,9,0],[8,0,9,0,1]],"retry":false,"authority":[]}),
            ),
            Some(5) => Ok(
                json!({"task":"credit_history","argv":["sh","ci/blood/check.sh","history"],
                "example":[[1,100,200,2,285],[],[1,2,2,3,1,1,31],[[0,1,0],[2,2,1],[6,0,1],[7,0]]],
                "scope":"synthetic","proof":"proof/credit/Frozen.lean","retry":false,"authority":[]}),
            ),
            _ => Err((27, 0)),
        },
        ("receipt_log", [v]) => {
            let mut session = Session::default();
            let replies = session.batch(&parse(v)?)?;
            render(&replies)
        }
        _ => Err((27, 0)),
    }
}
