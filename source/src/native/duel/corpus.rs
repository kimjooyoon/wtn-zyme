use std::io::Write;

#[derive(Clone, Copy, Default)]
struct Balance {
    has: u64,
    earned: u64,
}

impl Balance {
    fn credit(&mut self, part: Self) {
        self.has += part.has;
        self.earned += part.earned;
    }

    fn payment(&mut self, amount: u64) -> Option<Self> {
        let free = self.has.checked_sub(self.earned)?;
        let spent_earned = amount.saturating_sub(free);
        self.has = self.has.checked_sub(amount)?;
        self.earned = self.earned.checked_sub(spent_earned)?;
        let has = amount - amount.div_ceil(20);
        Some(Self {
            has,
            earned: spent_earned.min(has),
        })
    }

    fn row(self, who: usize, out: &mut Vec<u8>) -> Option<()> {
        out.extend_from_slice(br#"{"can_withdraw":"#);
        if self.has == self.earned {
            out.extend_from_slice(b"null");
        } else {
            write!(out, "{}", self.earned).ok()?;
        }
        writeln!(
            out,
            r#","has":{},"held":[],"today":0,"who":"a{who}"}}"#,
            self.has
        )
        .ok()
    }
}

pub(super) fn make(rounds: usize, salt: u16) -> Option<[Vec<u8>; 3]> {
    if !(1..=8192).contains(&rounds) {
        return None;
    }
    let mut balances = [Balance::default(); 64];
    let mut add = Vec::with_capacity(112 * rounds);
    let mut order = Vec::with_capacity(6 * rounds);
    let seed = usize::from(salt);
    let stride = 2 * (seed % 32) + 1;
    let offset = seed ^ (seed >> 6) ^ (seed >> 12);
    let distance = 2 * ((seed >> 5) % 32) + 1;
    for i in 0..rounds {
        let a = (offset + i * stride) % 64;
        let b = (a + distance) % 64;
        let mix = u64::from(salt) * (2 * i as u64 + 1);
        let deposit = 100 + mix % 97;
        let grant = 1 + (mix + 2) % 31;
        let offer = 50 + mix % 41;
        let pay = 18 + (mix + 3) % 25;
        let withdraw = 10 + mix % 17;
        writeln!(add, "deposit a{a} {deposit}").ok()?;
        writeln!(add, "grant a{a} {grant}").ok()?;
        writeln!(add, "offer c{i} a{a} {offer}").ok()?;
        writeln!(add, "cancel c{i} a{a}").ok()?;
        writeln!(add, "pay a{a} a{b} {pay}").ok()?;
        writeln!(add, "withdraw a{a} {withdraw}").ok()?;

        let payer = &mut balances[a];
        payer.credit(Balance {
            has: deposit + grant,
            earned: deposit,
        });
        if payer.has < offer {
            return None;
        }
        let received = payer.payment(pay)?;
        payer.earned = payer.earned.checked_sub(withdraw)?;
        payer.has = payer.has.checked_sub(withdraw)?;
        balances[b].credit(received);

        let other = if i.is_multiple_of(17) { 65535 } else { b ^ 32 };
        order.extend([a, b, other, a ^ 26, a, b]);
    }
    let mut queries = Vec::with_capacity(15 * order.len());
    let mut replies = Vec::with_capacity(72 * order.len());
    for who in order {
        writeln!(queries, "balance a{who}").ok()?;
        let balance = match who {
            65535 => Balance::default(),
            _ => *balances.get(who)?,
        };
        balance.row(who, &mut replies)?;
    }
    Some([add, queries, replies])
}

#[cfg(test)]
mod tests {
    use super::make;

    #[test]
    fn one_round_matches_pinned_wtn_bytes() {
        let [add, queries, replies] = make(1, 0).unwrap();
        assert_eq!(
            add,
            b"deposit a0 100
grant a0 3
offer c0 a0 50
cancel c0 a0
pay a0 a1 21
withdraw a0 10
"
        );
        assert_eq!(
            queries,
            b"balance a0
balance a1
balance a65535
balance a26
balance a0
balance a1
"
        );
        assert_eq!(
            replies,
            br#"{"can_withdraw":null,"has":72,"held":[],"today":0,"who":"a0"}
{"can_withdraw":18,"has":19,"held":[],"today":0,"who":"a1"}
{"can_withdraw":null,"has":0,"held":[],"today":0,"who":"a65535"}
{"can_withdraw":null,"has":0,"held":[],"today":0,"who":"a26"}
{"can_withdraw":null,"has":72,"held":[],"today":0,"who":"a0"}
{"can_withdraw":18,"has":19,"held":[],"today":0,"who":"a1"}
"#
        );
    }

    #[test]
    fn fee_can_leave_only_free_or_only_earned_tokens() {
        for (salt, expected) in [
            (
                28,
                r#"{"can_withdraw":0,"has":22,"held":[],"today":0,"who":"a29"}"#,
            ),
            (
                29,
                r#"{"can_withdraw":null,"has":23,"held":[],"today":0,"who":"a30"}"#,
            ),
        ] {
            let [_, _, replies] = make(1, salt).unwrap();
            assert_eq!(
                std::str::from_utf8(&replies).unwrap().lines().nth(1),
                Some(expected)
            );
        }
    }

    #[test]
    fn repeated_queries_see_the_final_ledger() {
        let [_, _, replies] = make(2, 0).unwrap();
        let rows: Vec<_> = std::str::from_utf8(&replies).unwrap().lines().collect();
        assert_eq!(
            rows[1],
            r#"{"can_withdraw":null,"has":91,"held":[],"today":0,"who":"a1"}"#
        );
        for i in [5, 6, 10] {
            assert_eq!(rows[i], rows[1]);
        }
    }

    #[test]
    fn round_limits_bound_all_three_streams() {
        for n in [0, 8193, usize::MAX] {
            assert!(make(n, 0).is_none());
        }
        for bytes in make(8192, u16::MAX).unwrap() {
            assert_eq!(bytes.last(), Some(&b'\n'));
            assert_eq!(bytes.iter().filter(|&&b| b == b'\n').count(), 49152);
        }
    }
}
