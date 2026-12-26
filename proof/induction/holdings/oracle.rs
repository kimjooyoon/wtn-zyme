use super::*;
use std::collections::BTreeMap;
use wtn_zyme::book::Receipt;

type Group = (u16, [u64; 3], Vec<u16>, [u16; 2], Vec<u64>, Vec<usize>);

pub fn history(spec: &Value) -> Vec<(usize, Event)> {
    let groups: Vec<Group> = from_value(spec["cases"].clone()).unwrap();
    let mut events = vec![];
    let mut offers = vec![];
    let mut cancels = vec![];
    for (actor, [n, amount, grant], mut ids, [first, count], values, deleted) in groups {
        let who = u64::from(actor);
        if n > 0 {
            events.push((n as usize, [2, who, 0, amount]));
        }
        if grant > 0 {
            events.push((1, [3, who, 0, grant]));
        }
        ids.extend((0..count).map(|i| first + i));
        for (k, &id) in ids.iter().enumerate() {
            offers.push((k, [5, who, u64::from(id), values[k % values.len()]]));
        }
        ids.sort_by_cached_key(|id| format!("c{id}"));
        for k in deleted {
            cancels.push((1, [6, who, u64::from(ids[k]), 0]));
        }
    }
    offers.sort_by_key(|(k, _)| *k);
    events.extend(offers.into_iter().map(|(_, e)| (1, e)));
    events.extend(cancels);
    events
}

#[derive(Default)]
pub struct Oracle {
    money: BTreeMap<u16, [u64; 2]>,
    open: BTreeMap<String, (u16, Item)>,
}

impl Oracle {
    pub fn new(agent: &mut Agent, events: &[Event]) -> Self {
        let reply = agent.request(&json!([38, events])).unwrap();
        assert_eq!(reply[0], 38);
        let rows: Vec<Receipt> = from_value(reply[1].clone()).unwrap();
        assert_eq!(rows.len(), events.len());
        let mut view = Self::default();
        for (&[op, who, id, n], r) in events.iter().zip(rows) {
            assert_eq!(r[0], 1);
            let actor = u16::try_from(who).unwrap();
            let key = format!("c{id}");
            view.money.insert(actor, [r[1], r[2]]);
            match op {
                2 | 3 => (),
                5 => {
                    assert_eq!(r[3], 1);
                    assert_eq!(r[4] + r[5], n);
                    let item = (
                        u16::try_from(id).unwrap(),
                        u32::try_from(r[4]).unwrap(),
                        u32::try_from(r[5]).unwrap(),
                    );
                    assert!(view.open.insert(key, (actor, item)).is_none());
                }
                6 => {
                    assert_eq!(&r[3..6], &[2, 0, 0]);
                    assert_eq!(view.open.remove(&key).unwrap().0, actor);
                }
                _ => unreachable!(),
            }
        }
        view
    }

    pub fn size(&self) -> usize {
        self.open.len()
    }

    pub fn tail(&self, actor: u16, len: usize) -> u16 {
        self.open
            .values()
            .rev()
            .filter(|(a, _)| *a == actor)
            .nth(len - 1)
            .unwrap()
            .1
            .0
    }

    pub fn query(&self, actor: u16, from: Option<u16>) -> Reading {
        let [free, earned] = self.money.get(&actor).copied().unwrap_or_default();
        let key = from.map(|id| format!("c{id}")).unwrap_or_default();
        let mut rows = self
            .open
            .range(key..)
            .filter_map(|(_, &(a, x))| (a == actor).then_some(x));
        let items = rows.by_ref().take(50).collect();
        (free, earned, rows.next().map(|x| x.0), items)
    }
}
