use lines::Name;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
struct Ranges(BTreeMap<u64, u64>);

impl Ranges {
    fn insert(&mut self, n: u64, count: &mut usize) -> Option<()> {
        let mut lo = n;
        let mut hi = n;
        if let Some((&a, &b)) = self.0.range(..=n).next_back() {
            if b >= n {
                return None;
            }
            if b + 1 == n {
                lo = a;
                self.0.remove(&a);
                *count -= 1;
            }
        }
        if let Some(end) = self.0.remove(&(n + 1)) {
            hi = end;
            *count -= 1;
        }
        self.0.insert(lo, hi);
        *count += 1;
        Some(())
    }
}

#[derive(Default)]
pub struct Ids {
    names: BTreeSet<Name>,
    by_width: [BTreeMap<Name, Ranges>; 19],
    pub ranges: usize,
}

impl Ids {
    pub fn add(&mut self, id: &str) -> Option<()> {
        if id.is_empty() || lines::events::name(id, 500).is_err() {
            return None;
        }
        let width = id.bytes().rev().take_while(u8::is_ascii_digit).count();
        if (1..=19).contains(&width) {
            let (prefix, tail) = id.split_at(id.len() - width);
            let table = &mut self.by_width[width - 1];
            let series = match table.get_mut(prefix) {
                Some(entry) => entry,
                None => table.entry(prefix.into()).or_default(),
            };
            series.insert(tail.parse().ok()?, &mut self.ranges)?;
        } else {
            if !self.names.insert(id.into()) {
                return None;
            }
            self.ranges += 1;
        }
        (self.ranges <= 65536).then_some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collision_free() {
        let mut ids = Ids::default();
        let mut all = BTreeSet::<String>::new();
        for i in (0..8192).map(|j| (j * 313) % 8192) {
            for key in [
                format!("a{i:04}"),
                format!("a{i}"),
                format!("가.{i:05}"),
                format!("{i:019}"),
                format!("{i:020}"),
            ] {
                assert_eq!(all.insert(key.clone()), ids.add(&key).is_some());
            }
        }
        for key in [
            "abc",
            "a0",
            "000",
            "a000",
            "a00",
            "9999999999999999999",
            "18446744073709551616",
            "가",
        ] {
            assert_eq!(all.insert(key.into()), ids.add(key).is_some());
        }
        for key in all {
            assert!(ids.add(&key).is_none())
        }
    }

    #[test]
    fn adjacent() {
        let mut ids = Ids::default();
        for j in (0..4096)
            .map(|j| j * 2)
            .chain((0..4096).rev().map(|j| j * 2 + 1))
        {
            ids.add(&format!("x.{j:09}")).unwrap()
        }
        assert_eq!(ids.ranges, 1)
    }
}
