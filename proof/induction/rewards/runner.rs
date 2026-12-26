mod model;
use model::{Evidence, Journal};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::env;
use std::fmt::Write;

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
