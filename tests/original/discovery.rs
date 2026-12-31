#[rustfmt::skip]
#[path = "discovery_policy.rs"]
mod policy;
use policy::{Budget, Finding, History, Origin, Outcome};
use sha2::{Digest, Sha256};

const MAX_SLOTS: usize = 64;

fn fee(unit: u64) -> u64 {
    (unit * 5).div_ceil(100)
}

pub fn pinned() -> bool {
    let src = include_str!("discovery_policy.rs").replacen(
        "#[derive(Clone, Copy, Default)]",
        "#[derive(Clone, Copy, Default, serde::Serialize)]",
        1,
    );
    wtn_zyme::discovery_ir()["wtn"][2] == hex::encode(Sha256::digest(src))
}

pub struct Original(History);

impl Original {
    pub fn order(
        history: &[[u64; 4]],
        budget: [u64; 5],
        rows: &[[u64; 7]],
    ) -> Option<([u8; 64], [u64; 3])> {
        if !(1..=MAX_SLOTS).contains(&rows.len()) {
            return None;
        }
        let mut book = Self::prepare(history)?;
        let (mut codes, mut totals) = ([0; 64], [0u64; 3]);
        for (i, row) in rows.iter().enumerate() {
            if row[6] > 127 {
                return None;
            }
            let mut request = [0; 12];
            request[..7].copy_from_slice(row);
            request[7..].copy_from_slice(&budget);
            let [answer, amount, charge, net] = book.check(request);
            codes[i] = u8::try_from(answer).ok()?;
            if answer == 3 {
                book.0.retain(
                    Origin {
                        need: row[0],
                        event: row[1],
                        author: row[2],
                    },
                    amount,
                )?;
            }
            totals[0] = totals[0].checked_add(amount)?;
            totals[1] = totals[1].checked_add(charge)?;
            totals[2] = totals[2].checked_add(net)?;
        }
        Some((codes, totals))
    }

    pub fn prepare(rows: &[[u64; 4]]) -> Option<Self> {
        let mut h = History::new();
        for &[need, event, author, gross] in rows {
            h.retain(
                Origin {
                    need,
                    event,
                    author,
                },
                gross,
            )?;
        }
        debug_assert_eq!(h.spent(), rows.iter().map(|r| r[3]).sum::<u64>());
        Some(Self(h))
    }

    pub fn check(&self, input: [u64; 12]) -> [u64; 4] {
        let [
            need,
            event,
            author,
            witness,
            ticket,
            first,
            flags,
            funder,
            unit,
            cap,
            per_operator,
            reserve,
        ] = input;
        let finding = Finding {
            origin: Origin {
                need,
                event,
                author,
            },
            witness,
            ticket,
            first,
            cleared: flags & 1 != 0,
            distinct: flags & 2 != 0,
            valid: flags & 4 != 0,
            gap: flags & 8 != 0,
            changed: flags & 16 != 0,
            withdrawn: flags & 32 != 0,
            disputed: flags & 64 != 0,
        };
        let budget = Budget {
            funder,
            unit,
            cap,
            per_operator: usize::try_from(per_operator).unwrap(),
            reserve,
        };
        match self.0.decide(finding, budget) {
            Outcome::Hold => [0, 0, 0, 0],
            Outcome::Prior => [1, 0, 0, 0],
            Outcome::Limit => [2, 0, 0, 0],
            Outcome::Discover => [3, unit, fee(unit), unit - fee(unit)],
        }
    }
}
