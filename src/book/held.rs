use super::*;

pub const PAGE: usize = 50;

fn key(actor: u16, id: u16) -> u64 {
    let (scale, width) = match id {
        0..=9 => (10000, 1),
        10..=99 => (1000, 2),
        100..=999 => (100, 3),
        1000..=9999 => (10, 4),
        _ => (1, 5),
    };
    let rank = u64::from(id) * scale * 8 + width;
    (u64::from(actor) << 48) | (rank << 16) | u64::from(id)
}

pub struct Held<'a> {
    book: &'a Book<64, true>,
    keys: Vec<u64>,
}

impl Book<64, true> {
    pub fn holdings(&self) -> Held<'_> {
        let mut keys = Vec::new();
        if self.held != 0 {
            let mut insert = |id: usize, c: Claim| {
                if c.phase == 1 && !self.retired.contains(id) {
                    keys.push(key(c.owner, id as u16))
                }
            };
            for (i, page) in self.claims.0.iter().enumerate() {
                if let Some(block) = page {
                    for (j, &c) in block.iter().enumerate() {
                        insert(i * 64 + j, c)
                    }
                }
            }
            if let Some((id, c)) = self.retired.pending {
                insert(id, c)
            }
            keys.sort_unstable();
        }
        Held { book: self, keys }
    }
}

impl Held<'_> {
    fn start(&self, actor: u16, from: u16) -> usize {
        let start = key(actor, from);
        self.keys.partition_point(|k| *k < start)
    }

    pub fn period(&self, ids: impl ExactSizeIterator<Item = (u16, Option<u16>)>) -> Option<usize> {
        const MAX: usize = 8;
        if !(2 * MAX..=MAX_EVENTS).contains(&ids.len()) {
            return None;
        }
        let mut words = ids.map(|(who, from)| (who, self.start(who, from.unwrap_or(0))));
        let mut probe = [(0, 0); 2 * MAX];
        for x in &mut probe {
            *x = words.next()?;
        }
        let p = (1..=MAX).find(|&p| probe[p..] == probe[..probe.len() - p])?;
        let mut phase = probe.len() % p;
        for x in words {
            if x != probe[phase] {
                return None;
            }
            phase += 1;
            if phase == p {
                phase = 0;
            }
        }
        Some(p)
    }

    pub fn page(
        &self,
        actor: u16,
        from: u16,
    ) -> (impl ExactSizeIterator<Item = [u32; 3]> + '_, Option<u16>) {
        let at = self.start(actor, from);
        let slice = &self.keys[at..self.keys.len().min(at + PAGE + 1)];
        let n = slice.partition_point(|k| (*k >> 48) == u64::from(actor));
        let more = (n > PAGE).then(|| slice[PAGE] as u16);
        let items = slice[..n.min(PAGE)].iter().map(|&k| {
            let id = k as u16;
            let c = self.book.claim(usize::from(id));
            [u32::from(id), c.free, c.earned]
        });
        (items, more)
    }
}

pub(super) fn for_writes(
    events: &[Value],
    plan: Option<&crate::Plan>,
    mut emit: impl FnMut(usize, Event) -> R<()>,
) -> R<()> {
    if plan.is_none()
        && let Some(program) = super::series::Series::parse(events)?
    {
        return program.emit(emit);
    }
    if events.len() > MAX_EVENTS {
        return Err((4, events.len()));
    }
    let mut kernel = plan.map(crate::Plan::kernel).transpose()?;
    let width = plan.map_or(0, crate::Plan::arity);
    if let Some(k) = &kernel {
        k.check_events(events.len().max(1))?;
        if width > 256 || width * events.len() > 1 << 20 {
            return Err((4, events.len()));
        }
    }
    let mut words = vec![0; width];
    for (i, row) in events.iter().enumerate() {
        let e = if let Some(k) = kernel.as_mut() {
            let inputs = row.as_array().filter(|v| v.len() == width).ok_or((25, i))?;
            for (v, input) in words.iter_mut().zip(inputs) {
                *v = input.as_u64().ok_or((25, i))?;
            }
            k.apply(&words)
                .map_err(|(code, _)| (code, i))?
                .try_into()
                .map_err(|_| (26, i))?
        } else {
            event(row, i)?
        };
        if !(2..=7).contains(&e[0]) {
            return Err((27, i));
        }
        emit(i, e)?;
    }
    Ok(())
}

pub(super) fn query(row: &Value, i: usize) -> R<(u16, Option<u16>)> {
    let number = |v: &Value| {
        v.as_u64()
            .and_then(|n| u16::try_from(n).ok())
            .ok_or((27, i))
    };
    match row.as_array().map(Vec::as_slice) {
        Some([who]) => Ok((number(who)?, None)),
        Some([who, from]) => Ok((number(who)?, Some(number(from)?))),
        _ => Err((27, i)),
    }
}

pub(crate) fn run(events: &Value, queries: &Value, plan: Option<&crate::Plan>) -> R<Value> {
    let events = events.as_array().ok_or((27, 1))?;
    let queries = queries.as_array().ok_or((27, 2))?;
    if !(1..=MAX_EVENTS).contains(&queries.len()) {
        return Err((4, queries.len()));
    }
    let mut book = Book::<64, true>::default();
    for_writes(events, plan, |i, e| {
        if book.apply(e)?[0] == 1 {
            Ok(())
        } else {
            Err((7, i))
        }
    })?;
    let view = book.holdings();
    let mut budget = MAX_EVENTS;
    let mut out = Vec::with_capacity(queries.len());
    for (i, row) in queries.iter().enumerate() {
        let (who, cursor) = query(row, i)?;
        let from = cursor.unwrap_or(0);
        let [free, earned] = book.balance(who);
        let (items, more) = view.page(who, from);
        budget = budget.checked_sub(items.len()).ok_or((4, i))?;
        out.push(Value::Array(vec![
            json!(free),
            json!(earned),
            json!(more),
            Value::Array(items.map(|v| json!(v)).collect()),
        ]));
    }
    Ok(Value::Array(vec![json!(57), Value::Array(out)]))
}

#[test]
fn decimal_claim_order_is_total_and_equal_to_wtn_bytes() {
    let mut ordered: Vec<_> = (0..=u16::MAX).collect();
    ordered.sort_unstable_by_key(|&i| key(0, i));
    let mut reference: Vec<_> = (0..=u16::MAX).collect();
    reference.sort_by_cached_key(|id| format!("c{id}"));
    assert_eq!(ordered, reference);
    assert!(key(0, ordered[ordered.len() - 1]) < key(1, ordered[0]));
}
