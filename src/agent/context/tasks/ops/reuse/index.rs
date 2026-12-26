use super::{MAX, Offer, Pick, R, Scan, Terms, Value, array, compact, json, review};
use crate::agent::context::{
    Context, Retained,
    tasks::{Answer, Pending},
};
use crate::library::hash;
use std::cmp::Reverse;

const ROWS: usize = 4096;

#[derive(Default, Clone, Copy)]
struct Entry {
    earned: u64,
    bytes: u16,
    mask: u8,
}

#[derive(Default)]
struct Index([Vec<Entry>; MAX]);

impl Index {
    fn build(offers: &[Offer]) -> R<Self> {
        let mut table = Self::default();
        let mut sums = [Entry::default(); 1 << MAX];
        for mask in 1usize..(1 << offers.len()) {
            let tail = mask & (mask - 1);
            let item = offers[mask.trailing_zeros() as usize];
            if item.earned == 0 || sums[tail].mask as usize != tail {
                continue;
            }
            let e = Entry {
                earned: sums[tail].earned + item.earned,
                bytes: sums[tail].bytes + item.bytes as u16,
                mask: mask as u8,
            };
            sums[mask] = e;
            table.0[mask.count_ones() as usize - 1].push(e);
        }
        for group in &mut table.0 {
            group.sort_unstable_by_key(|r| (r.bytes, Reverse(r.earned), r.mask));
            let mut high = 0;
            group.retain(|r| {
                if r.earned <= high {
                    return false;
                }
                high = r.earned;
                true
            });
            group.shrink_to_fit();
        }
        table.validate(offers)?;
        Ok(table)
    }

    fn validate(&self, offers: &[Offer]) -> R<()> {
        let end = 1usize << offers.len();
        let totals = |mask: usize| {
            let (mut earned, mut bytes) = (0, 0);
            for (i, row) in offers.iter().enumerate() {
                if mask & (1 << i) != 0 {
                    if row.earned == 0 {
                        return None;
                    }
                    earned += row.earned;
                    bytes += row.bytes;
                }
            }
            Some((earned, bytes))
        };
        for (i, bucket) in self.0.iter().enumerate() {
            let (mut width, mut high) = (0, 0);
            for p in bucket {
                let id = usize::from(p.mask);
                if id >= end
                    || id.count_ones() as usize != i + 1
                    || p.bytes <= width
                    || p.earned <= high
                    || totals(id) != Some((p.earned, u64::from(p.bytes)))
                {
                    return Err((31, id));
                }
                (width, high) = (p.bytes, p.earned);
            }
        }
        for mask in 1..end {
            let Some((earned, bytes)) = totals(mask) else {
                continue;
            };
            let group = &self.0[mask.count_ones() as usize - 1];
            let n = group.partition_point(|e| u64::from(e.bytes) <= bytes);
            if n == 0 {
                return Err((31, mask));
            }
            let p = group[n - 1];
            if p.earned < earned
                || (p.earned == earned && u64::from(p.bytes) == bytes && usize::from(p.mask) > mask)
            {
                return Err((31, mask));
            }
        }
        Ok(())
    }

    fn pick(&self, t: Terms) -> Pick {
        let mut best = Pick::default();
        for (i, group) in self.0[..t.limit as usize].iter().enumerate() {
            let n = group.partition_point(|e| u64::from(e.bytes) <= t.cap);
            if n == 0 {
                continue;
            }
            let e = group[n - 1];
            let candidate = Pick {
                margin: e.earned.saturating_sub(t.unit * (1 + i as u64)),
                bytes: e.bytes.into(),
                mask: e.mask.into(),
            };
            if candidate.key() > best.key() {
                best = candidate;
            }
        }
        best
    }

    fn row(&self, t: Terms) -> Value {
        let p = self.pick(t);
        let status = if p.mask == 0 {
            0
        } else if p.margin < t.minimum {
            1
        } else {
            2
        };
        json!([p.mask, p.margin, p.bytes, status])
    }

    fn sweep(&self, source: &Value) -> R<Vec<Value>> {
        let v = array(source, 3)?;
        if let [tag, units, minimums, limits, caps] = v
            && tag == "product"
        {
            let axes = [
                array(units, 0)?,
                array(minimums, 1)?,
                array(limits, 2)?,
                array(caps, 3)?,
            ];
            let mut n = 1usize;
            for a in axes {
                if a.is_empty() || a.len() > ROWS / n {
                    return Err((4, 3));
                }
                n *= a.len();
            }
            let mut rows = Vec::with_capacity(n);
            for unit in axes[0] {
                for minimum in axes[1] {
                    for limit in axes[2] {
                        for cap in axes[3] {
                            rows.push(self.row(Terms::fields(unit, minimum, limit, cap)?));
                        }
                    }
                }
            }
            return Ok(rows);
        }
        if !(1..=ROWS).contains(&v.len()) {
            return Err((4, 3));
        }
        v.iter()
            .map(|x| Terms::parse(x).map(|t| self.row(t)))
            .collect()
    }
}

pub(in crate::agent::context) struct Snapshot {
    pin: String,
    scan: Scan,
    index: Index,
}

impl Snapshot {
    fn record(q: &Value, id: u32, scan: Scan, mut pending: Pending) -> R<Answer> {
        let pin = hash(&q["args"]);
        let ready = scan.done;
        let mut result=scan.pending().unwrap_or_else(||json!({
            "state":"ready","revision":scan.args["revision"],"grant":false,"dispatch":false,"retry":false
        }));
        if result["state"] == "hold" {
            return Ok((vec![result], Retained::Lookup, pending));
        }
        let index = if ready {
            Index::build(scan.offers())?
        } else {
            Index::default()
        };
        result["link"] = json!([id, pin]);
        pending
            .edges
            .push(json!(["snapshot", id, pin, scan.pages, ready]));
        if ready {
            let live = scan.offers().iter().filter(|r| r.earned > 0).count();
            pending.edges.push(json!([
                "checked",
                616,
                1usize << live,
                index.0.iter().map(Vec::len).sum::<usize>(),
                index.0.iter().map(Vec::capacity).sum::<usize>() * std::mem::size_of::<Entry>()
            ]));
        }
        let state = Box::new(Self { pin, scan, index });
        Ok((vec![result], Retained::Reuse(state), pending))
    }

    fn plan(&self, terms: &Value) -> R<Value> {
        let t = Terms::parse(terms)?;
        Ok(self.scan.plan(t, self.index.pick(t)))
    }
}

impl Context {
    pub(in crate::agent::context) fn reuse(&self, q: &Value, id: u32, args: &[Value]) -> R<Answer> {
        if matches!(args.first().and_then(Value::as_u64), Some(5 | 6)) {
            return self.probe(q, id, args);
        }
        let mut pending = Pending {
            count: 1,
            ..Pending::default()
        };
        if let [mode, scope, allowed, pages] = args
            && mode == 0
        {
            let mut scan = Scan::start(scope, allowed)?;
            scan.load(pages)?;
            return Snapshot::record(q, id, scan, pending);
        }
        let [mode, link, rest @ ..] = args else {
            return Err((27, 0));
        };
        let [parent, pin] = array(link, 1)? else {
            return Err((27, 1));
        };
        let record = self.record(parent)?;
        let Retained::Reuse(state) = &record.retained else {
            return Err((36, 1));
        };
        if pin != &state.pin {
            return Err((31, 1));
        }
        pending.parents.insert(record.id);
        pending
            .edges
            .push(json!(["snapshot_ref", record.id, pin, mode]));
        if let [page] = rest
            && mode == 1
        {
            let mut scan = state.scan.clone();
            scan.advance(page)?;
            return Snapshot::record(q, id, scan, pending);
        }
        if !state.scan.done {
            return Err((36, 1));
        }
        let rows = match rest {
            [terms] if mode == 2 => vec![compact(state.plan(terms)?)],
            [terms, view] if mode == 3 => vec![review(&state.plan(terms)?, view)?],
            [terms] if mode == 4 => state.index.sweep(terms)?,
            _ => return Err((27, 0)),
        };
        pending.reused = 1;
        Ok((rows, Retained::Lookup, pending))
    }
}

#[cfg(test)]
#[test]
fn validates_independently_before_retention() {
    let x = Offer {
        earned: 19,
        bytes: 12,
        ..Offer::default()
    };
    let y = Offer {
        earned: 33,
        bytes: 24,
        ..Offer::default()
    };
    let rows = [x, x, y, Offer::default()];
    for case in 0..8 {
        let mut index = Index::build(&rows).unwrap();
        match case {
            0 => {
                index.0[0].pop();
            }
            1 => index.0[0][0].mask = 2,
            2 => index.0[0][0].earned += 1,
            3 => index.0[1].reverse(),
            4 => index.0[1][0].mask = 8,
            5 => index.0[1][0].bytes += 1,
            6 => index.0[0][0].mask = 16,
            _ => index.0[2].clear(),
        }
        assert_eq!(index.validate(&rows).unwrap_err().0, 31);
    }
}
