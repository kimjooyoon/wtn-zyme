use super::*;
use subject::Check;

struct Original {
    bytes: Vec<u8>,
    digest: String,
}

struct Batch {
    groups: Vec<(u64, Vec<usize>)>,
    anchors: Vec<Option<u64>>,
    used: u64,
    next: Option<u64>,
}

impl Batch {
    fn build(claims: &[Claim], states: &[Decision], reads: usize, bytes: u64) -> Option<Self> {
        let mut index = BTreeMap::new();
        let mut batch = Self {
            groups: Vec::new(),
            anchors: vec![None; claims.len()],
            used: 0,
            next: None,
        };
        for (slot, (c, state)) in claims.iter().zip(states).enumerate() {
            if state.key().is_none() {
                continue;
            }
            let origin = c.origin?;
            let i = if let Some(&i) = index.get(&origin) {
                i
            } else {
                let i = batch.groups.len();
                if i == reads || batch.next.is_some() {
                    continue;
                }
                let total = batch.used + c.version.size as u64;
                if total > bytes {
                    batch.next = Some(total);
                    continue;
                }
                batch.used = total;
                index.insert(origin, i);
                batch.groups.push((c.order, Vec::new()));
                i
            };
            let (anchor, slots) = &mut batch.groups[i];
            slots.push(slot);
            batch.anchors[slot] = Some(*anchor);
        }
        Some(batch)
    }

    fn originals(&self, claims: &[Claim], input: &Value) -> Option<BTreeMap<u64, Original>> {
        let mut orders: BTreeSet<_> = claims.iter().map(|c| c.order).collect();
        let mut replies = BTreeMap::new();
        for row in list(input, MAX_READS)? {
            let [order, body] = tuple(row)?;
            let order = id(order)?;
            let body = body.as_str()?;
            if !orders.remove(&order)
                || body.len() > 2 * MAX_BODY
                || !body.len().is_multiple_of(2)
                || !lower_hex(body)
            {
                return None;
            }
            replies.insert(order, body);
        }
        let mut originals = BTreeMap::new();
        for (order, slots) in &self.groups {
            if let Some(encoded) = replies.get(order) {
                let version = claims[slots[0]].version;
                if encoded.len() != version.size * 2 {
                    continue;
                }
                let bytes = hex::decode(encoded).ok()?;
                let digest = sha(&bytes);
                if digest == version.body {
                    originals.insert(*order, Original { bytes, digest });
                }
            }
        }
        Some(originals)
    }
}

struct Work {
    limit: u64,
    projected: u64,
    spent: u64,
}

impl Work {
    fn parse(v: &Value) -> Option<Self> {
        let [draft, limit] = tuple(v)?;
        let spent = number(draft)?;
        let limit = number(limit)?;
        (spent <= limit).then_some(Self {
            limit,
            projected: spent,
            spent,
        })
    }

    fn take(&mut self, charge: u64) -> bool {
        self.projected += charge;
        if self.projected > self.limit {
            return false;
        }
        self.spent += charge;
        true
    }
}

fn verdict(matched: bool) -> &'static str {
    if matched { "matched" } else { "mismatch" }
}

fn evaluate(op: u16, c: &Claim, body: Option<&Original>, work: &mut Work) -> (&'static str, u64) {
    let Some(body) = body else {
        return ("pending", 0);
    };
    match c.want.check {
        Check::Digest(expected) => (verdict(body.digest == expected), 0),
        Check::Text(rules, count) => {
            let Ok(source) = std::str::from_utf8(&body.bytes) else {
                return ("pending", 0);
            };
            if op == 827 {
                return ("admitted", count as u64);
            }
            let charge = (count * source.len()) as u64;
            if !work.take(charge) {
                return ("pending", 0);
            }
            (verdict(text::accepts(rules, source)), charge)
        }
        Check::Program => ("pending", 0),
    }
}

pub(super) fn plan(
    op: u16,
    args: &[&Value],
    evidence: &Evidence,
    states: Vec<Decision>,
) -> Option<Value> {
    let (reads, bytes) = if op == 824 {
        (number(args[6])?, u64::MAX)
    } else {
        let [reads, bytes] = tuple(args[6])?;
        (number(reads)?, number(bytes)?)
    };
    let reads = (reads as usize).min(MAX_READS);
    let batch = Batch::build(&evidence.claims, &states, reads, bytes)?;
    let mut deferred = Vec::new();
    if op <= 825 {
        for (i, state) in states.iter().enumerate() {
            if let Some(key) = state.key()
                && batch.anchors[i].is_none()
            {
                deferred.push(evidence.claims[i].ticket(key));
            }
        }
        return Some(if op == 824 {
            json!([batch.groups, deferred])
        } else {
            json!([batch.groups, deferred, batch.used, batch.next])
        });
    }
    let originals = batch.originals(&evidence.claims, args[7])?;
    let mut work = if op >= 828 {
        Work::parse(args[8])?
    } else {
        Work {
            limit: 0,
            projected: 0,
            spent: 0,
        }
    };
    let mut checked = BTreeMap::new();
    let mut rows = Vec::with_capacity(states.len());
    for (i, (c, state)) in evidence.claims.iter().zip(&states).enumerate() {
        let state = match (op, c.want.check) {
            (826, Check::Digest(_)) | (827, Check::Text(..)) | (828 | 829, _) => state,
            _ => &Decision::Pending,
        };
        let mut label = state.label();
        let mut charge = 0;
        if let Some(key) = state.key() {
            if let Some(&previous) = checked.get(key) {
                label = previous;
            } else {
                let body = batch.anchors[i].and_then(|id| originals.get(&id));
                (label, charge) = evaluate(op, c, body, &mut work);
                if op >= 828 {
                    checked.insert(key, label);
                }
            }
            if op >= 828 && label == "pending" {
                deferred.push(c.ticket(key));
            }
        }
        rows.push(if op == 826 {
            json!([c.order, c.want.id, label])
        } else {
            json!([c.order, c.want.id, label, charge])
        });
    }
    Some(if op < 828 {
        Value::Array(rows)
    } else {
        json!([
            rows,
            work.spent,
            work.projected.saturating_sub(work.limit),
            deferred
        ])
    })
}
