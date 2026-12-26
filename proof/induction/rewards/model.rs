use std::collections::BTreeSet;
use wtn_zyme::book::{Book, Receipt};

#[derive(Clone, Copy)]
pub(super) struct Evidence {
    pub(super) review: [u64; 11],
    pub(super) paid: [u64; 8],
    pub(super) row: Receipt,
}

impl Evidence {
    pub(super) fn lean(self) -> String {
        let join = |xs: &[u64]| xs.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
        format!(
            "⟨⟨{}⟩,⟨{}⟩,{:?}⟩",
            join(&self.review),
            join(&self.paid),
            self.row
        )
    }

    pub(super) fn new(free: u64, earned: u64, n: u64) -> Self {
        let fee = n.div_ceil(20);
        let used = free.min(n);
        let cost = fee.min(used);
        Self {
            review: [1, 1, 9, 2, 2, 1, 1, n, 1, 1, 1],
            paid: [1, 9, 1, 1, 2, n, fee, n - fee],
            row: [
                1,
                free - used,
                earned - (n - used),
                0,
                0,
                0,
                used - cost,
                n - used - (fee - cost),
                cost,
                fee - cost,
                0,
            ],
        }
    }
}

pub(super) struct Journal {
    pub(super) book: Book,
    seen: BTreeSet<(u64, u64)>,
}

impl Journal {
    pub(super) fn new(free: u64, earned: u64) -> Self {
        let mut book = Book::default();
        for (op, n) in [(3, free), (2, earned)] {
            if n != 0 {
                assert_eq!(book.apply([op, 1, 0, n]).unwrap()[0], 1)
            }
        }
        Self {
            book,
            seen: BTreeSet::new(),
        }
    }

    pub(super) fn snapshot(&self) -> [u64; 12] {
        let mut out = [0; 12];
        for i in 0..4 {
            out[2 * i..2 * i + 2].copy_from_slice(&self.book.balance(i as u16 + 1));
        }
        out[8..11].copy_from_slice(&self.book.observe([0, 1, 0, 0])[8..11]);
        out[11] = self.seen.len() as u64;
        out
    }

    pub(super) fn record(&mut self, e: Evidence) -> usize {
        let [
            source,
            question,
            text,
            author,
            reader,
            sponsor,
            reviewer,
            amount,
            consent,
            active,
            approved,
        ] = e.review;
        let [ledger, receipt, given, payer, recipient, gross, fee, net] = e.paid;
        if source != 1 || source != ledger || text == 0 || text != receipt || question == 0 {
            return 1;
        }
        if self.seen.contains(&(ledger, receipt)) {
            return 2;
        }
        if [consent, active, approved] != [1; 3]
            || author == 0
            || reader != author
            || [sponsor, reviewer].iter().any(|&a| a == 0 || a == author)
        {
            return 3;
        }
        if given != 1 || payer != sponsor || recipient != author || gross != amount {
            return 4;
        }
        if fee != gross.div_ceil(20) || net == 0 || gross.checked_sub(fee) != Some(net) {
            return 5;
        }
        let event = [7, payer, recipient, gross];
        if !self.book.accepts(event) {
            return 6;
        }
        let mut next = self.book.clone();
        if next.apply(event).unwrap() != e.row {
            return 7;
        }
        self.book = next;
        assert!(self.seen.insert((ledger, receipt)));
        0
    }
}
