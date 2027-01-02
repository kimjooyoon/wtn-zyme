use crate::{
    R, Value,
    floor::{LIMIT, LOST, NEVER, READ, Trace},
    json,
    tranche::Step,
};
mod rows;
pub use rows::Rows;

pub(crate) const STEPS: &[Step] = &[Step {
    id: 2370,
    key: "checkpoint.origins",
    name: "pq_floor_match",
    fields: &[
        "pq_floor_trace table",
        "pq_floor_trace steps",
        "1..7 observed, . omitted, ? required at lost write then stop",
    ],
    tags: "pq_floor_match wtn checkpoint reverse trace possible starts partial receipts conflict unknown",
    out: "hex masks bit id 0 absent, first_empty zero based, unknown [offset,old,target], synthetic",
    after: None,
}];

type Bins = [u128; LIMIT + 1];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Matches {
    pub starts: u128,
    pub ends: u128,
    pub first_empty: Option<u8>,
    pub unknown: Option<[u8; 3]>,
}

impl Matches {
    fn empty(i: usize) -> Self {
        Self {
            first_empty: Some(i as u8),
            ..Self::default()
        }
    }

    pub fn view(self) -> Value {
        let ends = self
            .unknown
            .is_none()
            .then(|| format!("{:017x}", self.ends));
        json!({"starts":format!("{:017x}",self.starts),"ends":ends,
            "first_empty":self.first_empty,"unknown":self.unknown,
            "scope":"synthetic","verified":false,"current":null,"retry":false})
    }
}

#[derive(Clone, Copy, Default)]
struct Partition {
    empty: u128,
    hit: u128,
    word: [u8; 2],
}

impl Partition {
    fn step(bins: &mut Bins, word: [u8; 2]) -> Self {
        let [guard, encoded] = word;
        let empty = bins[0];
        let hit = match guard {
            READ => bins[encoded as usize],
            NEVER => 0,
            g => {
                let origins = bins[g as usize];
                if encoded < LOST {
                    bins[g as usize] = 0;
                    bins[encoded as usize] |= origins;
                }
                origins
            }
        };
        Self { empty, hit, word }
    }

    fn matching(self, token: u8) -> u128 {
        let Self {
            empty,
            hit,
            word: [guard, _],
        } = self;
        match (guard, token) {
            (_, b'.') => u128::MAX,
            (_, b'?') => hit,
            (0, b'5') => hit,
            (0, b'2') => !hit,
            (0, _) => 0,
            (_, b'1') => empty,
            (READ, b'6') => hit,
            (READ, b'3') => !(hit | empty),
            (READ, _) => 0,
            (_, b'7') => hit,
            (_, b'4') => !(hit | empty),
            _ => 0,
        }
    }
}

#[derive(Clone, Copy)]
struct Shape {
    domain: u128,
    len: usize,
    loss: bool,
}

impl Shape {
    fn new(trace: &Trace) -> Self {
        let loss = trace.events().iter().position(|r| r[2] == 1);
        Self {
            domain: (1u128 << trace.points().len()) - 1,
            len: loss.map_or(trace.events().len(), |i| i + 1),
            loss: loss.is_some(),
        }
    }

    fn validate(self, observed: &[u8]) -> R<()> {
        if observed.len() != self.len {
            return Err((27, observed.len().min(self.len)));
        }
        let n = self.len - usize::from(self.loss);
        let invalid = |&c: &u8| (c != b'.') & (c.wrapping_sub(b'1') >= 7);
        let mut bad = false;
        for c in &observed[..n] {
            bad |= invalid(c);
        }
        if bad {
            return Err((27, observed[..n].iter().position(invalid).unwrap_or(n)));
        }
        if self.loss && observed[n] != b'?' {
            return Err((27, n));
        }
        Ok(())
    }
}

fn bins() -> Bins {
    std::array::from_fn(|i| 1u128 << i)
}

fn finish(starts: u128, bins: &Bins) -> Matches {
    let mut ends = 0;
    for (i, b) in bins.iter().enumerate() {
        if starts & b != 0 {
            ends |= 1u128 << i;
        }
    }
    Matches {
        starts,
        ends,
        ..Matches::default()
    }
}

fn filter(
    starts: &mut u128,
    observed: &[u8],
    parts: impl Iterator<Item = Partition>,
) -> Option<Matches> {
    for (i, (&token, p)) in observed.iter().zip(parts).enumerate() {
        *starts &= p.matching(token);
        if *starts == 0 {
            return Some(Matches::empty(i));
        }
        if token == b'?' {
            return Some(Matches {
                starts: *starts,
                unknown: Some([i as u8, p.word[0], p.word[1] ^ LOST]),
                ..Matches::default()
            });
        }
    }
    None
}

pub struct Index {
    shape: Shape,
    parts: [Partition; LIMIT],
    bins: Bins,
}

impl Trace {
    pub fn origins(&self, observed: &[u8]) -> R<Matches> {
        let shape = Shape::new(self);
        shape.validate(observed)?;
        let mut starts = shape.domain;
        let mut bins = bins();
        let parts = self.instructions().map(|w| Partition::step(&mut bins, w));
        let stop = filter(&mut starts, observed, parts);
        Ok(stop.unwrap_or_else(|| finish(starts, &bins)))
    }

    pub fn origin_index(&self) -> Index {
        let shape = Shape::new(self);
        let mut bins = bins();
        let mut parts = [Partition::default(); LIMIT];
        for (slot, word) in parts[..shape.len].iter_mut().zip(self.instructions()) {
            *slot = Partition::step(&mut bins, word);
        }
        Index { shape, parts, bins }
    }
}

impl Index {
    pub fn query(&self, observed: &[u8]) -> R<Matches> {
        self.shape.validate(observed)?;
        let mut starts = self.shape.domain;
        let stop = filter(&mut starts, observed, self.parts.iter().copied());
        Ok(stop.unwrap_or_else(|| finish(starts, &self.bins)))
    }
}

pub(crate) fn run(op: &str, args: &[&Value]) -> R<Value> {
    let ("pq_floor_match", [table, steps, pattern]) = (op, args) else {
        return Err((27, 0));
    };
    let trace = Trace::parse(&json!(0), table, steps)?;
    let observed = pattern.as_str().ok_or((27, 2))?;
    Ok(trace.origins(observed.as_bytes())?.view())
}
