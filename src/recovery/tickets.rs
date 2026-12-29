use super::{
    MAX, Review, Value,
    flights::{BYTES, CALLS, bounded, principal},
    json,
};
use crate::R;
use sha2::{Digest, Sha256};
use std::collections::HashMap;

pub type TicketRows<'a> = (&'a [(usize, Value)], &'a [Option<u16>]);

pub struct TicketTable<'a> {
    binding: &'a Value,
    owners: Vec<(usize, Value)>,
    slots: Vec<Option<u16>>,
}

impl<'a> TicketTable<'a> {
    pub fn compile(binding: &'a Value, approvals: &[&Value]) -> R<Self> {
        Self::build(binding, approvals, |_| {})
    }

    pub(super) fn build(
        binding: &'a Value,
        approvals: &[&Value],
        mut visit: impl FnMut(Review<'_>),
    ) -> R<Self> {
        let host = principal(binding)?;
        if !(1..=CALLS).contains(&approvals.len()) {
            return Err((4, 2));
        }
        bounded(&(74, binding, approvals))?;
        let mut known = HashMap::new();
        let mut owners = Vec::new();
        let mut slots = Vec::with_capacity(approvals.len());
        for (i, &approved) in approvals.iter().enumerate() {
            let slot = match known.entry(approved) {
                std::collections::hash_map::Entry::Occupied(e) => *e.get(),
                std::collections::hash_map::Entry::Vacant(e) => {
                    let slot = if let Some(review) = Review::compile(host, approved) {
                        if owners.len() == MAX {
                            return Err((4, i));
                        }
                        let index = owners.len() as u16;
                        owners.push((i, review.ticket()));
                        visit(review);
                        Some(index)
                    } else {
                        None
                    };
                    *e.insert(slot)
                }
            };
            slots.push(slot);
        }
        Ok(Self {
            binding,
            owners,
            slots,
        })
    }

    pub fn rows(&self, live: &Value) -> Option<TicketRows<'_>> {
        (live == self.binding).then_some((&self.owners, &self.slots))
    }

    pub(super) fn fingerprint(&self, approvals: &[&Value]) -> R<(String, usize)> {
        let table = (&self.owners, &self.slots);
        let mut digest = Sha256::new();
        digest.update(b"zyme.tickets.1\0");
        digest.update(serde_json::to_vec(&(self.binding, approvals)).map_err(|_| (27, 1))?);
        let bytes = serde_json::to_vec(&table).map_err(|_| (27, 2))?;
        digest.update(&bytes);
        let size = bytes.len();
        if size > BYTES {
            return Err((4, 2));
        }
        Ok((hex::encode(digest.finalize()), size))
    }

    fn reply(&self, approvals: &[&Value], limit: u64) -> R<Value> {
        let (seal, size) = self.fingerprint(approvals)?;
        let payload = if size as u64 <= limit {
            serde_json::to_value((&self.owners, &self.slots)).map_err(|_| (27, 2))?
        } else {
            Value::Null
        };
        Ok(json!([
            74,
            seal,
            self.slots.len(),
            self.owners.len(),
            self.slots.iter().flatten().count(),
            size,
            payload,
            false
        ]))
    }
}

pub(super) fn batch(frame: &Value) -> R<Value> {
    let [_, binding, rows, limit] = frame.as_array().ok_or((27, 0))?.as_slice() else {
        return Err((27, 0));
    };
    let rows = rows.as_array().ok_or((27, 2))?;
    if rows.len() > CALLS {
        return Err((4, 2));
    }
    let limit = limit.as_u64().ok_or((27, 3))?;
    let approvals = rows.iter().collect::<Vec<_>>();
    TicketTable::compile(binding, &approvals)?.reply(&approvals, limit)
}

pub(super) fn schema() -> [Value; 2] {
    [
        json!({"wire":[74,"binding","approved[]","payload_budget_B"],
        "binding":["host:[market_sha256,actor]","deals_revision_sha256"],
        "approved":"[buy,quote]|[maker_op,ids,cost]","limits":[CALLS,MAX,BYTES],
        "keep":"host-approved originals and binding","authority":[],"dispatch":false,"retry":false}),
        json!({"out":[74,"table_sha256","count","distinct","valid","payload_B","payload|null",false],
        "payload":["[first_input_index0,ticket][]","ticket_index0_or_null[]"],
        "match":"exact_approval_same_binding","hold":"null","payment":"unknown",
        "next":[72,"same_binding","[original,ticket][]","remapped_host_events"],
        "restore":"restore_reads"}),
    ]
}
