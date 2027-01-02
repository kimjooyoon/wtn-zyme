use super::{Op, Probe, SLOTS, Subject};

#[derive(Clone, Copy, Default, Eq, PartialEq)]
enum Kind {
    #[default]
    Fix,
    Retest,
    Dispute,
    Resolution,
}

#[derive(Clone, Copy, Default)]
struct Link {
    id: u64,
    revision: u64,
    parent: Option<u8>,
    kind: Kind,
}

pub struct Log {
    links: [Link; SLOTS],
    len: u8,
    disputes: [u64; SLOTS],
    closed: u64,
}

impl Default for Log {
    fn default() -> Self {
        Self {
            links: [Link::default(); SLOTS],
            len: 0,
            disputes: [0; SLOTS],
            closed: 0,
        }
    }
}

impl Log {
    pub(super) fn count(&self) -> u8 {
        self.len
    }

    fn slot(&self, id: u64) -> Option<u8> {
        self.links[..usize::from(self.len)]
            .iter()
            .position(|l| l.id == id)
            .map(|i| i as u8)
    }

    pub fn fix(&self, id: u64) -> Option<u8> {
        self.slot(id)
            .filter(|&i| self.links[usize::from(i)].kind == Kind::Fix)
    }

    pub fn observe(&self, probe: Probe) -> u8 {
        if !probe.valid() {
            return b'x';
        }
        let Some(i) = self.slot(probe.id) else {
            return b'?';
        };
        let link = self.links[usize::from(i)];
        let parent = |l: Link| l.parent.map(|k| self.links[usize::from(k)]);
        let prior = parent(link);
        let id = prior.map_or(0, |p| p.id);
        let subject = match link.kind {
            Kind::Fix => Subject::Fix(id),
            Kind::Retest => Subject::Retest(id),
            Kind::Dispute => Subject::Dispute(id),
            Kind::Resolution => {
                let Some(fix) = prior.and_then(parent) else {
                    return b'?';
                };
                Subject::Resolution(fix.id, id)
            }
        };
        if link.revision == probe.review && subject == probe.subject {
            b'e'
        } else {
            b'c'
        }
    }

    pub fn note(&mut self, op: Op, review: u64) -> Option<bool> {
        if review == 0 {
            return None;
        }
        let (id, parent, kind) = match op {
            Op::Fix(id, p) => (id, p, Kind::Fix),
            Op::Retest(id, p) => (id, p, Kind::Retest),
            Op::Dispute(id, p) => (id, p, Kind::Dispute),
            Op::Resolve(id, fix, obj, seen) => {
                if super::project([0, 1, 1, review, 1, 1, seen]) == 0 {
                    return None;
                }
                let p = self.links[self.slot(obj)? as usize];
                if p.kind != Kind::Dispute || p.parent != Some(self.fix(fix)?) || seen <= p.revision
                {
                    return None;
                }
                (id, obj, Kind::Resolution)
            }
            _ => return None,
        };
        if id == 0 {
            return None;
        }
        let parent = if parent == 0 {
            None
        } else {
            Some(self.slot(parent)?)
        };
        if let Some(old) = self.slot(id) {
            let prior = self.links[old as usize];
            return (prior.parent == parent
                && prior.kind == kind
                && (kind != Kind::Resolution || prior.revision == review))
                .then_some(false);
        }
        if usize::from(self.len) >= SLOTS {
            return None;
        }
        match (kind, parent) {
            (Kind::Dispute, Some(fix)) => {
                if self.links[fix as usize].kind != Kind::Fix {
                    return None;
                }
                self.disputes[fix as usize] |= 1u64 << self.len;
            }
            (Kind::Resolution, Some(obj)) => {
                let bit = 1u64 << obj;
                if self.closed & bit != 0 {
                    return None;
                }
                self.closed |= bit;
            }
            _ => (),
        }
        self.links[self.len as usize] = Link {
            id,
            revision: review,
            parent,
            kind,
        };
        self.len += 1;
        Some(true)
    }

    pub fn status(&self, slot: u8) -> Option<u8> {
        if slot >= self.len || self.links[slot as usize].kind != Kind::Fix {
            return None;
        }
        Some(self.project(slot).1)
    }

    pub(super) fn project(&self, slot: u8) -> (u64, u8) {
        let all = self.disputes[slot as usize];
        let status = if all == 0 {
            b'n'
        } else if all & !self.closed != 0 {
            b'o'
        } else {
            b'r'
        };
        (self.links[slot as usize].id, status)
    }
}
