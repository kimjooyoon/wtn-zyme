use super::{MAX, Review, Value, json, pin, scope};
use crate::R;
use std::{collections::HashMap, io};
mod close;
pub(super) mod restore;
pub(super) use close::schema as close_schema;
pub use close::{reconcile, replay_images};

pub(super) const CALLS: usize = 4096;
pub(super) const BYTES: usize = 1 << 18;

struct Budget(usize);

impl io::Write for Budget {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0 = self
            .0
            .checked_sub(buf.len())
            .ok_or(io::ErrorKind::WriteZero)?;
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(super) fn bounded(v: &impl serde::Serialize) -> R<()> {
    serde_json::to_writer(Budget(BYTES), v).map_err(|_| (4, 0))
}

struct Source<'a> {
    op: &'a str,
    seal: &'a str,
    read: Option<Value>,
    index: Option<usize>,
}

impl<'a> Source<'a> {
    fn compile(host: &Value, approved: &'a Value, ticket: &'a Value) -> Option<Self> {
        let compiled = Review::compile(host, approved)?;
        if !compiled.bound(ticket) {
            return None;
        }
        Some(Self {
            op: compiled.operation,
            seal: ticket[2].as_str()?,
            read: Some(compiled.request()),
            index: None,
        })
    }

    fn select(
        &mut self,
        observation: &Value,
        allowed: Option<&[Value]>,
        known: &mut HashMap<(&'a str, &'a str), usize>,
        reads: &mut Vec<Value>,
    ) -> R<Option<usize>> {
        if !Review::uncertain(self.op, observation) {
            return Ok(None);
        }
        let query = match self.index {
            Some(i) => &reads[i],
            None => self.read.as_ref().ok_or((31, 0))?,
        };
        if allowed.is_some_and(|actions| !actions.contains(query)) {
            return Ok(None);
        }
        if self.index.is_none() {
            let next = reads.len();
            let hit = *known.entry((self.op, self.seal)).or_insert(next);
            if hit == next {
                reads.push(self.read.take().ok_or((31, 0))?);
            } else if reads[hit] != *query {
                return Err((31, 0));
            } else {
                self.read = None;
            }
            self.index = Some(hit);
        }
        Ok(self.index)
    }
}

pub struct ReadPlan<'a> {
    binding: &'a Value,
    reads: Vec<Value>,
    slots: Vec<Option<usize>>,
    owners: Vec<usize>,
}

pub(super) fn principal(binding: &Value) -> R<&Value> {
    let [host, revision] = binding.as_array().ok_or((27, 1))?.as_slice() else {
        return Err((27, 1));
    };
    if scope(host).is_none() || !revision.as_str().is_some_and(pin) {
        return Err((27, 1));
    }
    Ok(host)
}

impl<'a> ReadPlan<'a> {
    pub fn compile(binding: &'a Value, reviews: &Value, events: &Value) -> R<Self> {
        let host = principal(binding)?;
        let reviews = reviews
            .as_array()
            .filter(|v| (1..=MAX).contains(&v.len()))
            .ok_or((27, 2))?;
        let events = events
            .as_array()
            .filter(|v| (1..=CALLS).contains(&v.len()))
            .ok_or((27, 3))?;
        bounded(&(72, binding, reviews, events))?;
        let mut sources = Vec::with_capacity(reviews.len());
        for (i, row) in reviews.iter().enumerate() {
            let [approved, ticket] = row.as_array().ok_or((27, i))?.as_slice() else {
                return Err((27, i));
            };
            sources.push(Source::compile(host, approved, ticket));
        }
        Self::select(binding, &mut sources, None, events)
    }

    fn select(
        binding: &'a Value,
        sources: &mut [Option<Source<'_>>],
        mapping: Option<&[Option<u16>]>,
        events: &[Value],
    ) -> R<Self> {
        let mut known = HashMap::new();
        let mut reads = Vec::new();
        let mut owners = Vec::new();
        let mut slots = Vec::with_capacity(events.len());
        for (i, event) in events.iter().enumerate() {
            let [slot, obs, rest @ ..] = event.as_array().ok_or((27, i))?.as_slice() else {
                return Err((27, i));
            };
            let owner = slot
                .as_u64()
                .and_then(|v| usize::try_from(v).ok())
                .ok_or((27, i))?;
            let allowed = match rest {
                [] => None,
                [v] => Some(
                    v.as_array()
                        .filter(|r| r.len() <= MAX)
                        .ok_or((27, i))?
                        .as_slice(),
                ),
                _ => return Err((27, i)),
            };
            let owner = match mapping {
                Some(map) => match *map.get(owner).ok_or((27, i))? {
                    Some(index) => usize::from(index),
                    None => {
                        slots.push(None);
                        continue;
                    }
                },
                None => owner,
            };
            slots.push(match sources.get_mut(owner).ok_or((27, i))? {
                Some(s) => s.select(obs, allowed, &mut known, &mut reads)?,
                None => None,
            });
            if reads.len() > owners.len() {
                owners.push(owner);
            }
        }
        let plan = Self {
            binding,
            reads,
            slots,
            owners,
        };
        bounded(&plan.output())?;
        Ok(plan)
    }

    pub fn reads(&self, live: &Value) -> Option<&[Value]> {
        (live == self.binding).then_some(&self.reads)
    }

    pub fn route(&self, live: &Value, observed: &[(&Value, &Value)]) -> Option<&[Option<usize>]> {
        let reads = self.reads(live)?;
        if reads.len() != observed.len()
            || reads
                .iter()
                .zip(observed)
                .any(|(read, (request, page))| read != *request || page["revision"] != live[1])
        {
            return None;
        }
        Some(&self.slots)
    }

    fn output(&self) -> impl serde::Serialize + '_ {
        (
            72,
            self.binding,
            &self.reads,
            &self.slots,
            json!({"authority":[],"dispatch":false,"retry":false}),
        )
    }
}

pub(crate) fn batch(frame: &Value) -> R<Value> {
    let [_, binding, reviews, events] = frame.as_array().ok_or((27, 0))?.as_slice() else {
        return Err((27, 0));
    };
    let plan = ReadPlan::compile(binding, reviews, events)?;
    serde_json::to_value(plan.output()).map_err(|_| (27, 0))
}

pub(super) fn schema() -> [Value; 2] {
    [
        json!({
            "wire":[72,"binding","reviews","events"],
            "binding":["host:[market_sha256,actor]","deals_revision_sha256"],
            "reviews":[1,MAX,"[approved,saved_ticket]"],
            "events":[1,CALLS,"[review_index0,observation,allowed_actions?]"],
            "observation":["operation","before_append|after_append|after_commit|unknown","reply|null"],
            "dispatch":false,"retry":false
        }),
        json!({
            "out":[72,"binding","reads[]","read_index0_or_null[]",{"authority":[],"dispatch":false,"retry":false}],
            "reads":["receipts","earnings"],"order":"first_eligible","bytes":[BYTES,BYTES],
            "scope":"single_immutable_host_snapshot","join":"host_verify_live_binding_ordered_queries_and_each_page_revision",
            "hold":"null","dispatch":false,"retry":false
        }),
    ]
}
