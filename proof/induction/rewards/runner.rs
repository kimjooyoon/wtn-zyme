use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::env;
use std::fmt::Write;
use wtn_zyme::book::{Book, Receipt};

#[derive(Clone, Copy)]
struct Evidence {
    review: [u64; 11],
    paid: [u64; 8],
    row: Receipt,
}

impl Evidence {
    fn lean(self) -> String {
        let join = |xs: &[u64]| xs.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
        format!(
            "⟨⟨{}⟩,⟨{}⟩,{:?}⟩",
            join(&self.review),
            join(&self.paid),
            self.row
        )
    }

    fn new(free: u64, earned: u64, n: u64) -> Self {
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

struct Journal {
    book: Book,
    seen: BTreeSet<(u64, u64)>,
}

impl Journal {
    fn new(free: u64, earned: u64) -> Self {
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

    fn snapshot(&self) -> [u64; 12] {
        let mut out = [0; 12];
        for i in 0..4 {
            out[2 * i..2 * i + 2].copy_from_slice(&self.book.balance(i as u16 + 1));
        }
        out[8..11].copy_from_slice(&self.book.observe([0, 1, 0, 0])[8..11]);
        out[11] = self.seen.len() as u64;
        out
    }

    fn record(&mut self, e: Evidence) -> usize {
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

#[derive(Default)]
struct Audit {
    counts: [u64; 8],
    cases: Vec<Value>,
    proofs: Vec<String>,
}

impl Audit {
    fn run(&mut self, free: u64, earned: u64, seq: &[(Evidence, usize)], live: bool) {
        let mut j = Journal::new(free, earned);
        let mut credited = vec![];
        for &(e, expected) in seq {
            let before = j.snapshot();
            let count = j.book.len();
            let status = j.record(e);
            let after = j.snapshot();
            assert_eq!(status, expected, "{:?} {:?}", e.review, e.paid);
            assert_eq!(count + usize::from(status == 0), j.book.len());
            if status != 0 {
                assert_eq!(before, after);
            } else {
                let [_, _, _, payer, recipient, gross, fee, net] = e.paid;
                assert_ne!(payer, recipient);
                assert_eq!(recipient, e.review[3]);
                let bal = |s: &[u64; 12], i: u64| s[(i * 2 - 2) as usize] + s[(i * 2 - 1) as usize];
                assert_eq!(bal(&after, payer) + gross, bal(&before, payer));
                assert_eq!(bal(&after, recipient), bal(&before, recipient) + net);
                assert_eq!(after[8] + after[9], before[8] + before[9] + fee);
                assert_eq!(after[11], before[11] + 1);
            }
            assert_eq!(after[..10].iter().step_by(2).sum::<u64>(), free);
            assert_eq!(after[1..10].iter().step_by(2).sum::<u64>(), earned);
            assert_eq!(after[10], 0);
            self.counts[status] += 1;
            if live {
                let result = [&[status as u64][..], &after[..]].concat();
                let seed = format!("(replay (seed {free} {earned}) [{}])", credited.join(","));
                self.proofs.push(format!(
                    "snapshot {seed} = {before:?} ∧ probe {seed} {} = {result:?}",
                    e.lean()
                ));
            }
            if status == 0 {
                credited.push(e.lean())
            }
            self.cases
                .push(json!([e.review, e.paid, e.row, before, status, after]));
        }
    }

    fn emit(&self) {
        let mut proof = String::from("import Rewards\nnamespace Rewards\n");
        for (i, block) in self.proofs.chunks(6).enumerate() {
            writeln!(
                proof,
                "theorem replay{i} :\n    {} := by decide +kernel\nrun_cmd audit [``replay{i}]",
                block.join(" ∧\n    ")
            )
            .unwrap();
        }
        proof.push_str("end Rewards\n");
        std::fs::write(env::var_os("REWARD_CASES").unwrap(), proof).unwrap();
    }
}

fn adversarial(a: &mut Audit) {
    let good = Evidence::new(0, 1000, 100);
    let mut alias = good;
    alias.review[1] = 2;
    let mut other = good;
    other.review[1] = 3;
    other.review[3] = 4;
    other.review[4] = 4;
    let mut second = good;
    second.review[1] = 4;
    second.review[2] = 10;
    second.paid[1] = 10;
    second.row = [1, 0, 800, 0, 0, 0, 0, 190, 0, 10, 0];
    a.run(
        0,
        1000,
        &[
            (other, 4),
            (good, 0),
            (alias, 2),
            (other, 2),
            (second, 0),
            (good, 2),
        ],
        true,
    );
    a.run(0, 1000, &[(alias, 0), (good, 2)], true);
    let mut renamed = alias;
    renamed.paid[1] = 10;
    let mut redirected = good;
    redirected.paid[4] = 4;
    let mut self_pay = good;
    self_pay.review[5] = 2;
    self_pay.paid[3] = 2;
    let mut self_review = good;
    self_review.review[6] = 2;
    let mut swapped = good;
    swapped.paid[6] = 4;
    swapped.paid[7] = 96;
    let mut overdrawn = good;
    overdrawn.review[7] = 1001;
    overdrawn.paid[5..].copy_from_slice(&[1001, 51, 950]);
    let mut spoof = good;
    spoof.row[2] -= 1;
    spoof.row[7] += 1;
    let mut wrong_kind = good;
    wrong_kind.row.swap(1, 2);
    a.run(
        0,
        1000,
        &[
            (renamed, 1),
            (redirected, 4),
            (self_pay, 3),
            (self_review, 3),
            (swapped, 5),
            (overdrawn, 6),
            (spoof, 7),
            (wrong_kind, 7),
            (good, 0),
            (redirected, 2),
        ],
        true,
    );
    for (i, (v, code)) in [
        (2, 1),
        (0, 1),
        (10, 1),
        (4, 3),
        (4, 3),
        (3, 4),
        (2, 3),
        (99, 4),
        (0, 3),
        (0, 3),
        (0, 3),
    ]
    .into_iter()
    .enumerate()
    {
        let mut e = good;
        e.review[i] = v;
        a.run(0, 1000, &[(e, code)], true);
    }
    for (i, (v, code)) in [
        (2, 1),
        (10, 1),
        (0, 4),
        (2, 4),
        (4, 4),
        (99, 4),
        (4, 5),
        (96, 5),
    ]
    .into_iter()
    .enumerate()
    {
        let mut e = good;
        e.paid[i] = v;
        a.run(0, 1000, &[(e, code)], true);
    }
    for i in 0..11 {
        let mut e = good;
        e.row[i] ^= 1 << 63;
        a.run(0, 1000, &[(e, 7)], true);
    }
    for n in [1000000001, u64::MAX] {
        let mut e = good;
        let fee = n.div_ceil(20);
        e.paid[5..].copy_from_slice(&[n, fee, n - fee]);
        e.review[7] = n;
        a.run(0, 1000, &[(e, 6)], true);
    }
}

fn boundaries(a: &mut Audit) {
    for n in [2u64, 19, 20, 21, 39, 40, 41, 99, 100, 101, 1000, 1000000000] {
        let fee = n.div_ceil(20);
        let total = n.max(1000);
        for free in BTreeSet::from([0, fee - 1, fee, fee + 1, fee + 2, n - 1, n, total]) {
            let earned = total - free;
            let e = Evidence::new(free, earned, n);
            let live =
                (n == 100 && (5..=7).contains(&free)) || (n == 1000000000 && free == fee + 1);
            a.run(free, earned, &[(e, 0), (e, 2)], live);
        }
    }
}

fn main() {
    let mut a = Audit::default();
    adversarial(&mut a);
    boundaries(&mut a);
    if env::args().nth(2).as_deref() == Some("1") {
        a.emit()
    }
    let mut report =
        json!({"rust":{"cases":a.cases.len(),"verdicts":a.counts,"witnesses":a.proofs.len()}});
    let selected = env::args().nth(1).unwrap_or_default();
    if !selected.is_empty() {
        report["selected"] = a.cases[selected.parse::<usize>().unwrap()].clone()
    }
    println!("{report}");
}
