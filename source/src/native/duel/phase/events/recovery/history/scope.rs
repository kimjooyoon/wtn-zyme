pub(crate) const FILE: &str =
    "wtn-zyme/source/src/native/duel/phase/events/recovery/history/scope.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/history_scope.smt2",
    include_bytes!("../../../../../../../../proof/ledger/history_scope.smt2"),
);

pub(in crate::native) fn link(g: &mut crate::Graph) {
    let model = format!("wtn-zyme/{}", PROOF.0);
    if g.data.files.contains(FILE) && g.data.files.contains(&model) {
        for (id, file) in super::join::LINKS {
            if g.data.files.contains(file) {
                g.data.link(id, "checked_by", &model);
                g.data.link(id, "checked_by", FILE);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::PROOF;
    use crate::native::{duel::rules, pipe};
    use serde_json::{Value, json};
    use std::process::Command;
    use wtn_zyme::{
        Agent,
        book::{
            fused::history::{History, WIRE},
            phase::sweep::MAX_READS,
        },
    };

    fn trace(model: &[u8]) -> Vec<u8> {
        pipe::exchange(
            Command::new("z3").args(["-T:8", "-in", "-smt2"]),
            model,
            256,
            "history_scope",
        )
        .unwrap()
    }

    #[test]
    fn charged_every_cut_and_checked_both_authority_limits() {
        let model = std::str::from_utf8(PROOF.1).unwrap();
        assert_eq!(trace(PROOF.1), rules::TRACE);
        for (good, bad, query) in [
            ("(bvor oldMask bits)", "bits", 0),
            ("(ite (bvult oldLo lo) oldLo lo)", "lo", 0),
            ("(ite (bvugt oldHi hi) oldHi hi)", "hi", 0),
            ("(bvule classic plainMax)", "true", 1),
            ("(bvule total totalMax)", "true", 1),
            ("(bvule total budget)", "(bvule delta budget)", 1),
            ("(= needsBudget supplied)", "(=> supplied needsBudget)", 1),
            (
                "(bvadd past delta)",
                "(ite (= oldMask bits) past (bvadd past delta))",
                1,
            ),
        ] {
            assert_eq!(model.matches(good).count(), 1);
            let changed = trace(model.replace(good, bad).as_bytes());
            assert_eq!(
                changed.split(|b| *b == b'\n').nth(query),
                Some(&b"sat"[..]),
                "{good}"
            );
        }
    }

    fn tickets(a: &mut Agent, n: usize) -> Vec<Value> {
        let mut q = a.tool(&json!({"call":"find","args":["show","snapshot_prepare"],"tokens":4096,"remaining":65536}))["data"][2]["example"].clone();
        q[9] = json!(2 * WIRE);
        (0..n)
            .map(|i| {
                q[7] = json!(256 * i);
                a.request(&q).unwrap()[3][2].take()
            })
            .collect()
    }

    fn saved(a: &mut Agent, t: &Value, map: &Value) -> Value {
        let read = a.request(&json!([64, 120, t, map, 2 * WIRE])).unwrap();
        let budget = (map[0] == 128 || map[0] == 142).then_some(&read[3][1]);
        json!([64, 129, t, read, budget, false])
    }

    fn join(a: &mut Agent, rows: &[Value]) -> Result<Value, (u32, usize)> {
        a.request(&json!([64, 146, rows, 2 * WIRE]))
    }

    #[test]
    fn permission_union_and_budgets_match_explicit_plans_in_every_order() {
        let mut a = Agent::open(None).unwrap();
        let t = tickets(&mut a, 3);
        let merged = a.request(&json!([64, 117, t])).unwrap();
        let mut maps: Vec<_> = (1..=7)
            .map(|m| json!([m, [[m * 100, 1, m + 1, 1]]]))
            .collect();
        maps.extend([
            json!([128, [[7, 1], [0, 9, 0, 2]]]),
            json!([142, "phases c7 c3 c3 c0\n"]),
            json!([2, [[65535, -1, 2, 1]]]),
        ]);
        let bank: Vec<Vec<_>> = t
            .iter()
            .map(|t| maps.iter().map(|map| saved(&mut a, t, map)).collect())
            .collect();
        let n = maps.len();
        for x in 0..n.pow(3) {
            let order = [x / (n * n), x / n % n, x % n];
            let inputs = order.map(|i| &maps[i]);
            let rows: [Value; 3] = std::array::from_fn(|i| bank[i][order[i]].clone());
            let plan = a
                .request(&json!([64, 120, merged, inputs, 2 * WIRE]))
                .unwrap();
            let mut total = 0;
            let mut mask = 0;
            let mut lo = u16::MAX;
            let mut hi = 0;
            for r in &rows {
                let info = &r[3][3];
                total += info[1].as_u64().unwrap() as usize;
                mask |= info[2].as_u64().unwrap() as u8;
                lo = lo.min(info[3][0].as_u64().unwrap() as u16);
                hi = hi.max(info[3][1].as_u64().unwrap() as u16);
            }
            let charge = rows.iter().any(|r| !r[4].is_null()).then_some(total);
            let result = join(&mut a, &rows).unwrap();
            assert_eq!(result, json!([64, 146, plan, charge, false]));
            let bytes = hex::decode(result[2][4].as_str().unwrap()).unwrap();
            let key = hex::decode(merged[2].as_str().unwrap())
                .unwrap()
                .try_into()
                .unwrap();
            let program = History::open(&bytes, &key).unwrap();
            assert_eq!(program.scope(), (mask, [lo, hi]));
            assert_eq!(program.window_positions(), charge);
            assert_eq!(result[2][3][1], total);
        }
    }

    #[test]
    fn equal_selectors_retain_their_full_charge_across_modalities() {
        let mut a = Agent::open(None).unwrap();
        let t = tickets(&mut a, 34);
        let classic = json!([1, [[0, 1, 32768, 1]]]);
        let tiny = json!([4, [[65535, 0, 1, 1]]]);
        let mixed = json!([128, [[0, 32768, 0, 1024]]]);
        let mut rows: Vec<_> = t[..32].iter().map(|t| saved(&mut a, t, &classic)).collect();
        let full = join(&mut a, &rows).unwrap();
        assert_eq!(full[2][3][1], 1 << 20);
        assert!(full[3].is_null());
        rows.push(saved(&mut a, &t[32], &json!([128, [[0, 1]]])));
        assert_eq!(join(&mut a, &rows).unwrap()[3], (1 << 20) + 1);
        rows.push(saved(&mut a, &t[33], &tiny));
        assert_eq!(join(&mut a, &rows), Err((4, 33)));
        let mut rows = vec![saved(&mut a, &t[0], &mixed)];
        assert_eq!(MAX_READS, 33554432);
        assert_eq!(join(&mut a, &rows).unwrap()[3], MAX_READS);
        rows.push(saved(&mut a, &t[1], &tiny));
        assert_eq!(join(&mut a, &rows), Err((4, 1)));
    }
}
