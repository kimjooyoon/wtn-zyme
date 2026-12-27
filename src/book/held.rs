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

    pub fn coordinate(&self, (actor, from): (u16, Option<u16>)) -> (u16, usize) {
        (actor, self.start(actor, from.unwrap_or(0)))
    }

    pub fn period(&self, ids: impl ExactSizeIterator<Item = (u16, Option<u16>)>) -> Option<usize> {
        const MAX: usize = 8;
        if !(2 * MAX..=MAX_EVENTS).contains(&ids.len()) {
            return None;
        }
        let mut words = ids.map(|query| self.coordinate(query));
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
#[cfg(test)]
mod coordinate_tests {
    use super::*;
    use std::collections::BTreeMap;

    type Ledger = Book<64, true>;
    type Page = (Vec<[u32; 3]>, Option<u16>);

    struct Entry {
        owner: u16,
        name: String,
        item: [u32; 3],
    }

    fn apply(book: &mut Ledger, event: Event) {
        assert_eq!(book.apply(event).unwrap()[0], 1, "{event:?}");
    }

    fn fixture() -> (Ledger, Vec<Entry>) {
        let mut book = Ledger::default();
        let mut entries = Vec::new();
        let mut low = vec![0, 1, 10, 100, 1000, 11, 2, 20];
        low.extend((0..100u16).rev().map(|i| 10_000 + 3 * i));
        let high = vec![8, 65, 655, 6553, 9, 90, u16::MAX];
        for (owner, ids) in [(0, low), (u16::MAX, high)] {
            let who = u64::from(owner);
            apply(&mut book, [2, who, 0, 4096]);
            apply(&mut book, [3, who, 0, 3]);
            for (i, id) in ids.into_iter().enumerate() {
                let amount = 5 + u32::from(id % 29);
                let free = if i == 0 { 3 } else { 0 };
                apply(&mut book, [5, who, u64::from(id), u64::from(amount)]);
                entries.push(Entry {
                    owner,
                    name: format!("c{id}"),
                    item: [u32::from(id), free, amount - free],
                });
            }
        }
        entries.sort_unstable_by(|a, b| (a.owner, &a.name).cmp(&(b.owner, &b.name)));
        (book, entries)
    }

    fn page(view: &Held<'_>, who: u16, from: u16) -> Page {
        let (items, next) = view.page(who, from);
        (items.collect(), next)
    }

    fn compare(view: &Held<'_>, entries: &[Entry]) {
        let mut seen = BTreeMap::new();
        let mut aliases = [false; 3];
        let cursors = [
            0, 1, 2, 8, 9, 10, 11, 19, 20, 21, 64, 65, 66, 99, 100, 655, 999, 1000, 6553, 9999,
            10_000, 10_001, 10_002, 10_003, 10_133, 10_134, 10_135, 10_136, 10_156, 10_159, 10_162,
            10_285, 10_296, 10_297, 10_298, 65534, 65535,
        ];
        for who in [0, 1, 65534, 65535] {
            for from in cursors {
                let cursor = format!("c{from}");
                let at = entries
                    .iter()
                    .take_while(|e| (e.owner, &e.name) < (who, &cursor))
                    .count();
                let (owner, start) = view.coordinate((who, Some(from)));
                assert_eq!(owner, who);
                assert_eq!(start, at, "{who}/{from}");
                let mut suffix = entries[at..].iter().take_while(|e| e.owner == who);
                let expected: Vec<_> = suffix.by_ref().take(50).map(|e| e.item).collect();
                let next = suffix.next().map(|e| e.item[0] as u16);
                let actual = page(view, who, from);
                assert_eq!(actual, (expected, next), "{who}/{from}");
                let kind = match (actual.0.is_empty(), actual.1) {
                    (true, _) => 0,
                    (false, None) => 1,
                    (false, Some(_)) => 2,
                };
                if let Some(prior) = seen.insert((who, start), actual.clone()) {
                    assert_eq!(prior, actual, "{who}/{from}");
                    aliases[kind] = true;
                }
            }
        }
        assert_eq!(aliases, [true; 3]);
    }

    #[test]
    fn equivalent_starts_match_decimal_pages_and_continuations() {
        let (book, entries) = fixture();
        let view = book.holdings();
        compare(&view, &entries);
        let mut cursor = 0;
        for (len, next) in [(50, Some(10_135)), (50, Some(10_285)), (8, None)] {
            let (items, more) = page(&view, 0, cursor);
            assert_eq!((items.len(), more), (len, next));
            assert_eq!(items[0][0], u32::from(cursor));
            cursor = more.unwrap_or(0);
        }
        for (from, len, next) in [
            (10_156, 50, Some(20)),
            (10_159, 50, None),
            (10_162, 49, None),
        ] {
            let (items, more) = page(&view, 0, from);
            assert_eq!((items.len(), more), (len, next));
        }
    }

    #[test]
    fn same_absolute_start_across_owners_is_insufficient() {
        let (book, _) = fixture();
        let view = book.holdings();
        assert_eq!(view.start(0, 65535), view.start(65535, 0));
        assert_eq!(page(&view, 0, 65535), (Vec::new(), None));
        let (items, next) = page(&view, 65535, 0);
        assert_eq!((items.len(), items[0][0], next), (7, 65, None));
        assert_eq!(page(&view, 65535, 65535).0[0][0], 65535);
    }

    #[test]
    fn cancellation_can_change_only_the_continuation_at_the_same_start() {
        let (book, mut entries) = fixture();
        let retained = book.holdings();
        let mut head = book.clone();
        apply(&mut head, [6, 0, 10_135, 0]);
        assert_eq!(head.len(), book.len() + 1);
        entries.retain(|e| e.item[0] != 10_135);
        let current = head.holdings();
        compare(&current, &entries);
        assert_eq!(retained.start(0, 0), current.start(0, 0));
        let before = page(&retained, 0, 0);
        let after = page(&current, 0, 0);
        assert_eq!(before.0, after.0);
        assert_eq!((before.1, after.1), (Some(10_135), Some(10_138)));
    }

    #[test]
    fn an_insert_splits_a_previously_equivalent_cursor_pair() {
        let (book, _) = fixture();
        let retained = book.holdings();
        let mut head = book.clone();
        apply(&mut head, [5, 0, 10_002, 17]);
        let current = head.holdings();
        assert_eq!(retained.start(0, 10_001), retained.start(0, 10_003));
        assert_eq!(page(&retained, 0, 10_001), page(&retained, 0, 10_003));
        assert_eq!(retained.start(0, 10_001), current.start(0, 10_001));
        assert_ne!(current.start(0, 10_001), current.start(0, 10_003));
        assert_eq!(page(&current, 0, 10_001).0[0], [10_002, 0, 17]);
        assert_eq!(page(&current, 0, 10_003).0[0][0], 10_003);
    }
}
