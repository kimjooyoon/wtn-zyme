use super::{Block, Entry, Group};
use crate::{PAGE, R};
use lines::Name;
use std::collections::BTreeMap;

pub(super) const LIMIT: usize = 1 << 18;

struct Row {
    start: u32,
    length: u16,
    actor: u16,
    fund: u16,
    amount: u32,
    earned: u32,
    slot: u32,
}

impl Row {
    fn id<'a>(&self, names: &'a str) -> &'a str {
        let start = self.start as usize;
        &names[start..start + usize::from(self.length)]
    }
}

#[derive(Default)]
pub(super) struct Index {
    pub(super) actors: Vec<Name>,
    pub(super) funds: Vec<Name>,
    ids: String,
    rows: Vec<Row>,
    order: Vec<Vec<u32>>,
}

impl Index {
    pub(super) fn add(
        &mut self,
        id: &str,
        actor: u16,
        fund: u16,
        amount: u64,
        earned: u64,
    ) -> Option<()> {
        if self.rows.len() >= LIMIT || earned > amount || amount > 1_000_000_000 {
            return None;
        }
        let row = Row {
            start: self.ids.len().try_into().ok()?,
            length: id.len().try_into().ok()?,
            actor,
            fund,
            amount: amount.try_into().ok()?,
            earned: earned.try_into().ok()?,
            slot: 0,
        };
        self.rows.push(row);
        self.ids.push_str(id);
        Some(())
    }

    pub(super) fn seal(&mut self, groups: &mut BTreeMap<Name, Group>) -> Option<()> {
        let ids = &self.ids;
        self.rows.sort_unstable_by(|a, b| a.id(ids).cmp(b.id(ids)));
        let mut previous = "";
        self.order.reserve(self.funds.len());
        for key in &self.funds {
            let n = usize::try_from(groups.get(key)?.orders).ok()?;
            self.order.push(Vec::with_capacity(n));
        }
        for (i, row) in self.rows.iter_mut().enumerate() {
            let id = row.id(ids);
            if previous >= id {
                return None;
            }
            previous = id;
            let slots = self.order.get_mut(usize::from(row.fund))?;
            row.slot = slots.len().try_into().ok()?;
            slots.push(i.try_into().ok()?);
        }
        for g in groups.values_mut() {
            let slots = self.order.get(usize::from(g.ordinal))?;
            if slots.len() as u64 != g.orders {
                return None;
            }
            g.blocks.reserve(slots.len().div_ceil(PAGE));
            for page in slots.chunks(PAGE) {
                let mut mixed = 0;
                for (i, &slot) in page.iter().enumerate() {
                    let row = &self.rows[slot as usize];
                    if row.amount != row.earned {
                        mixed |= 1u64 << i;
                    }
                }
                g.blocks.push(Block {
                    mixed,
                    ..Block::default()
                });
            }
        }
        Some(())
    }

    pub(super) fn find(&self, id: &str, who: &str) -> Option<(Name, usize, bool, u64)> {
        let i = self
            .rows
            .binary_search_by(|row| row.id(&self.ids).cmp(id))
            .ok()?;
        let row = &self.rows[i];
        Some((
            self.funds[usize::from(row.fund)].clone(),
            row.slot as usize,
            self.actors[usize::from(row.actor)] == who,
            u64::from(row.earned),
        ))
    }

    pub(super) fn independent(&self, group: &Group, actor: u16) -> bool {
        self.order[usize::from(group.ordinal)]
            .iter()
            .enumerate()
            .all(|(i, &slot)| {
                self.rows[slot as usize].actor != actor
                    || group.blocks[i / PAGE].cancelled & (1u64 << (i % PAGE)) != 0
            })
    }

    pub(super) fn entries<'a>(
        &'a self,
        group: &'a Group,
        from: &str,
    ) -> impl Iterator<Item = R<Entry>> + 'a {
        let slots = &self.order[usize::from(group.ordinal)];
        let start = slots.partition_point(|&i| self.rows[i as usize].id(&self.ids) < from);
        slots[start..].iter().map(move |&i| {
            let row = &self.rows[i as usize];
            let mut entry = Entry {
                id: row.id(&self.ids).into(),
                payer: self.actors[usize::from(row.actor)].clone(),
                amount: row.amount.into(),
                earned: row.earned.into(),
                free: (row.amount - row.earned).into(),
                phase: "funding",
            };
            let slot = row.slot as usize;
            group.blocks[slot / PAGE].show(&mut entry, slot % PAGE, group.phase);
            Ok(entry)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use deals::Fund;

    fn group(ordinal: u16, orders: u64) -> Group {
        Group {
            ordinal,
            orders,
            counted: 0,
            mixed_counted: 0,
            fund: Fund::default(),
            blocks: Vec::new(),
            phase: "funding",
        }
    }

    #[test]
    fn identity_is_global() {
        let mut index = Index {
            actors: vec!["p".into(), "q".into()],
            funds: vec!["z".into(), "a".into()],
            ..Default::default()
        };
        let mut groups = BTreeMap::from([("z".into(), group(0, 2)), ("a".into(), group(1, 1))]);
        index.add("가", 0, 0, 2, 2).unwrap();
        index.add("1", 0, 0, 2, 2).unwrap();
        index.add("가", 1, 1, 3, 2).unwrap();
        assert!(index.seal(&mut groups).is_none());
    }

    #[test]
    fn all_slots_and_cursors_follow_name_order() {
        let mut index = Index {
            actors: vec!["q".into(), "가".into()],
            funds: vec!["z".into(), "a".into()],
            ..Default::default()
        };
        let mut groups = BTreeMap::from([("z".into(), group(0, 151)), ("a".into(), group(1, 151))]);
        let mut reference = BTreeMap::new();
        for i in (0u32..302).rev() {
            let id = format!("한-{i}");
            let earned = if i % 2 == 0 {
                1_000_000_000
            } else {
                (i + 2).into()
            };
            let amount = earned + u64::from(i % 2 != 0 && i % 3 == 0);
            let fund = (i % 2) as u16;
            let actor = ((i / 2) % 2) as u16;
            index.add(&id, actor, fund, amount, earned).unwrap();
            reference.insert(id, (fund, actor, amount, earned));
        }
        index.seal(&mut groups).unwrap();
        assert_eq!(index.find("한-00", "q"), None);
        for g in groups.values_mut() {
            let rows = reference
                .iter()
                .filter(|(_, row)| row.0 == g.ordinal)
                .collect::<Vec<_>>();
            for (slot, (id, &(_, actor, amount, earned))) in rows.iter().copied().enumerate() {
                let (key, found, owner, value) = index.find(id, "q").unwrap();
                assert_eq!(key, index.funds[usize::from(g.ordinal)]);
                assert_eq!((slot, actor == 0, earned), (found, owner, value));
                let block = &mut g.blocks[slot / PAGE];
                let mask = 1u64 << (slot % PAGE);
                assert_eq!(block.mixed & mask != 0, amount != earned);
                if slot % 2 == 1 {
                    block.cancelled |= mask;
                } else if slot % 3 == 1 {
                    block.paid |= mask;
                } else {
                    block.reduced |= block.mixed & mask;
                }
            }
            for start in [0, 1, 49, 50, 51, 99, 100, 149, 150] {
                let from = rows[start].0;
                let actual = index.entries(g, from).collect::<R<Vec<_>>>().unwrap();
                assert_eq!(actual.len(), rows.len() - start);
                for (slot, row) in actual.iter().enumerate() {
                    let i = start + slot;
                    let (id, &(_, actor, amount, earned)) = rows[i];
                    assert_eq!(row.id, id.as_str());
                    assert_eq!(row.payer, index.actors[usize::from(actor)]);
                    let phase = if i % 2 == 1 {
                        "cancelled"
                    } else if i % 3 == 1 {
                        "paid"
                    } else {
                        "funding"
                    };
                    assert_eq!(row.phase, phase);
                    assert_eq!(row.free, 0);
                    assert_eq!(row.earned, if phase == "funding" { earned } else { 0 });
                    assert_eq!(row.amount, if phase == "funding" { earned } else { amount });
                }
            }
            assert!(!index.independent(g, 0));
            for b in &mut g.blocks {
                b.cancelled = u64::MAX;
            }
            assert!(index.independent(g, 0) && index.independent(g, 1));
        }
    }

    #[test]
    fn capacity_and_exact_widths() {
        let mut index = Index::default();
        assert_eq!(std::mem::size_of::<Row>(), 24);
        assert!(index.add("z", 0, 0, u64::MAX, 2).is_none());
        assert!(index.add("z", 0, 0, 2, u64::MAX).is_none());
        assert!(index.add("z", 0, 0, 2, 3).is_none());
        assert!(index.add("z", 0, 0, 1_000_000_001, 2).is_none());
        for _ in 0..LIMIT {
            index.add("9", 8191, 8191, 1_000_000_000, 2).unwrap();
        }
        assert!(index.add("10", 1, 1, 2, 2).is_none());
        assert_eq!((index.rows.len(), index.ids.len()), (LIMIT, LIMIT));
    }
}
